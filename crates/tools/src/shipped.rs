//! The helpers that come inside DDM's own download (the owner's decision, 2026-12-08: a video
//! works from the first click, with nothing to fetch first and no other site to depend on): a
//! `helpers` folder beside the program in the Windows setup and zips, made by the app's
//! `--ship-helpers` (tools/installer/build.ps1) with the same checked installs as everywhere
//! else ([`ship`]). It is laid out as the tools folder is (`<helper>/<version>/…`,
//! `<helper>/current.json`), its programs' paths relative to their helper's folder
//! ([`crate::read_current`]), so the folder works wherever DDM is.
//!
//! DDM never changes it (Program Files may not be writable): a newer release is installed into
//! the data folder's tools, as before, and the newer of the two is used ([`own_or_shipped`]). The
//! person's own programs (Helpers..., `chosen`) still come first.

use std::path::{Path, PathBuf};

use crate::{Error, Installed, newer};

/// The folder's name, beside the program.
pub const FOLDER: &str = "helpers";

/// The helpers shipped with this copy of DDM, when it has them: `helpers` beside the program, or
/// the folder `MDM_SHIPPED_HELPERS` names (tests of a build that isn't installed).
pub fn dir() -> Option<PathBuf> {
    let d = match std::env::var_os("MDM_SHIPPED_HELPERS") {
        Some(d) => PathBuf::from(d),
        None => std::env::current_exe().ok()?.parent()?.join(FOLDER),
    };
    d.is_dir().then_some(d)
}

/// The newer of the data folder's copy and the shipped one; the shipped one when both are the
/// same version (nothing to keep in the data folder).
pub fn newest(own: Option<Installed>, shipped: Option<Installed>) -> Option<Installed> {
    match (own, shipped) {
        (Some(o), Some(s)) => Some(if newer(&o.version, &s.version) { o } else { s }),
        (o, s) => o.or(s),
    }
}

/// DDM's copy of a helper: the newer of the one in `dir` (the data folder's tools) and the one
/// shipped with DDM, each read by `own` (the helper's own reader of a tools folder).
pub(crate) fn own_or_shipped(dir: &Path, own: fn(&Path) -> Option<Installed>) -> Option<Installed> {
    own_or_shipped_in(dir, dir_unless(dir).as_deref(), own)
}

/// The shipped folder, unless it is `dir` itself (the build's own `--ship-helpers` run).
fn dir_unless(dir: &Path) -> Option<PathBuf> {
    self::dir().filter(|d| d != dir)
}

fn own_or_shipped_in(
    dir: &Path,
    shipped: Option<&Path>,
    own: fn(&Path) -> Option<Installed>,
) -> Option<Installed> {
    newest(own(dir), shipped.and_then(own))
}

/// The helpers DDM ships on this system, by their folder names: yt-dlp everywhere it ships them,
/// ffmpeg where DDM installs it (Windows), the Dannex Player's mpv where DDM installs it.
pub fn helpers() -> Vec<&'static str> {
    let mut list = vec!["yt-dlp"];
    if crate::needed::installs_ffmpeg() {
        list.push("ffmpeg");
    }
    if crate::mpv::installs() {
        list.push("mpv");
    }
    list
}

/// Fill `out` with the helpers to ship ([`helpers`]), each installed and checked as DDM installs
/// it anywhere (yt-dlp's checksum list signed by its key, ffmpeg's and the player's published
/// checksums), then made ready to move: the current version only, its program's path relative
/// ([`make_relative`]). Run again on the same folder, it downloads only what has a newer release.
pub async fn ship(
    out: &Path,
    net: &mdm_engine::Options,
) -> Result<Vec<(String, Installed)>, Error> {
    std::fs::create_dir_all(out)?;
    let mut got = Vec::new();
    for name in helpers() {
        let i = match name {
            "yt-dlp" => crate::install_latest(out, net, None).await?,
            "ffmpeg" => crate::ffmpeg::install_latest(out, net, None).await?,
            _ => crate::mpv::install_latest(out, net, None).await?,
        };
        make_relative(&out.join(name), &i)?;
        got.push((name.to_owned(), i));
    }
    Ok(got)
}

/// Keep only `now`'s version in `root` (a helper's folder) and write its `current.json` with the
/// program's path relative to `root`.
fn make_relative(root: &Path, now: &Installed) -> Result<(), Error> {
    let rel = now
        .exe
        .strip_prefix(root)
        .map_err(|_| {
            Error::BadRelease(format!(
                "{} is outside {}",
                now.exe.display(),
                root.display()
            ))
        })?
        .to_owned();
    let json = serde_json::to_vec_pretty(&Installed {
        version: now.version.clone(),
        exe: rel,
    })
    .map_err(std::io::Error::other)?;
    craft_atomic::atomic_write(&root.join("current.json"), &json)?;
    // Nothing else: an earlier version kept for rollback, or a cut-off download.
    for e in std::fs::read_dir(root)?.flatten() {
        let name = e.file_name();
        if name == "current.json" || name.to_string_lossy() == now.version {
            continue;
        }
        let path = e.path();
        if path.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(version: &str, exe: &str) -> Installed {
        Installed {
            version: version.into(),
            exe: exe.into(),
        }
    }

    #[test]
    fn the_newer_copy_is_used_the_shipped_one_when_both_are_the_same() {
        let own = at("2026.12.10", "own");
        let shipped = at("2026.12.05", "shipped");
        assert_eq!(
            newest(Some(own.clone()), Some(shipped.clone())),
            Some(own.clone())
        );
        let same = at("2026.12.10", "shipped");
        assert_eq!(newest(Some(own.clone()), Some(same.clone())), Some(same));
        assert_eq!(newest(None, Some(shipped.clone())), Some(shipped));
        assert_eq!(newest(Some(own.clone()), None), Some(own));
        assert_eq!(newest(None, None), None);
    }

    /// A shipped folder (relative paths) is found wherever it is, and a data folder's copy only
    /// wins when it is newer.
    #[test]
    fn a_shipped_helper_is_read_where_it_is() {
        let shipped = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = shipped.path().join("yt-dlp");
        std::fs::create_dir_all(root.join("2026.12.05")).unwrap();
        std::fs::write(root.join("2026.12.05").join("yt-dlp.exe"), b"x").unwrap();
        std::fs::write(root.join("old.zip"), b"cut off").unwrap();
        std::fs::create_dir_all(root.join("2026.11.23")).unwrap();
        let abs = root.join("2026.12.05").join("yt-dlp.exe");
        make_relative(&root, &at("2026.12.05", abs.to_str().unwrap())).unwrap();
        let json = std::fs::read_to_string(root.join("current.json")).unwrap();
        assert!(
            !json.contains(
                shipped
                    .path()
                    .to_str()
                    .unwrap()
                    .replace('\\', "\\\\")
                    .as_str()
            )
        );
        assert!(!root.join("old.zip").exists() && !root.join("2026.11.23").exists());

        let read = |d: &Path| crate::read_current(&d.join("yt-dlp")).filter(|i| i.exe.is_file());
        let got = own_or_shipped_in(data.path(), Some(shipped.path()), read).unwrap();
        assert_eq!(got.version, "2026.12.05");
        assert_eq!(got.exe, abs);

        // A newer one in the data folder wins; an older one doesn't.
        crate::put(
            data.path(),
            "yt-dlp",
            "2026.12.20",
            "yt-dlp.exe",
            b"y",
            "https://x/",
        )
        .unwrap();
        let got = own_or_shipped_in(data.path(), Some(shipped.path()), read).unwrap();
        assert_eq!(got.version, "2026.12.20");
        crate::put(
            data.path(),
            "yt-dlp",
            "2026.12.01",
            "yt-dlp.exe",
            b"z",
            "https://x/",
        )
        .unwrap();
        let got = own_or_shipped_in(data.path(), Some(shipped.path()), read).unwrap();
        assert_eq!(got.version, "2026.12.05");
    }

    #[test]
    fn the_ffmpeg_and_the_player_ship_where_ddm_installs_them() {
        let list = helpers();
        assert_eq!(list[0], "yt-dlp");
        assert_eq!(list.contains(&"ffmpeg"), cfg!(windows));
        assert_eq!(list.contains(&"mpv"), crate::mpv::installs());
    }
}
