//! What reads the scripts YouTube gives its videos' addresses with (#351, #352, #360): yt-dlp
//! needs a JavaScript runtime for them, and without one YouTube has only its sound, or nothing,
//! to offer. This computer's own is used when it has one (Deno, Node.js, Bun:
//! `proc::environment`). Where it has none, DDM gets Deno the first time a page needs it (the
//! app's `autohelpers::scripts`): one program, its newest release from its own page at its fixed
//! address (never GitHub's API, as `ffmpeg` says), checked against the SHA-256 published with
//! it, kept in `tools/deno/<version>/`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::{Error, Installed, make_current, mark_downloaded};

/// Deno's newest release: its page's address, followed, names the version.
const LATEST_PAGE: &str = "https://github.com/denoland/deno/releases/latest";
const DOWNLOADS: &str = "https://github.com/denoland/deno/releases/download";

/// The program's folder in DDM's tools folder.
const FOLDER: &str = "deno";

/// The largest program taken out of a release (2.9.9's is about 130 MB).
const AT_MOST: u64 = 600 << 20;

/// The release's file for this system; None where Deno has none.
fn asset() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "deno-x86_64-pc-windows-msvc.zip",
        ("windows", "aarch64") => "deno-aarch64-pc-windows-msvc.zip",
        ("linux", "x86_64") => "deno-x86_64-unknown-linux-gnu.zip",
        ("linux", "aarch64") => "deno-aarch64-unknown-linux-gnu.zip",
        ("macos", "x86_64") => "deno-x86_64-apple-darwin.zip",
        ("macos", "aarch64") => "deno-aarch64-apple-darwin.zip",
        _ => return None,
    })
}

/// Whether the videos of `page`'s site need their page's scripts read.
pub fn needed_for(page: &str) -> bool {
    let host = url::Url::parse(page)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default();
    ["youtube.com", "youtu.be", "youtube-nocookie.com"]
        .iter()
        .any(|site| host == *site || host.ends_with(&format!(".{site}")))
}

/// Whether something here reads them: this computer's own runtime, or DDM's.
pub fn there() -> bool {
    crate::proc::has_js_runtime() || own_program().is_some()
}

/// DDM's own, as last found (asked for every look-up and by the windows: the disk is read once).
static OWN: Mutex<Option<Option<PathBuf>>> = Mutex::new(None);

pub(crate) fn own_program() -> Option<PathBuf> {
    let mut own = OWN.lock().unwrap_or_else(|e| e.into_inner());
    own.get_or_insert_with(|| {
        let dir = crate::tools_dir()?;
        installed(&dir).map(|i| i.exe)
    })
    .clone()
}

/// DDM's copy in `dir`, or the one shipped with DDM.
pub fn installed(dir: &Path) -> Option<Installed> {
    crate::shipped::own_or_shipped(dir, |dir| {
        crate::read_current(&dir.join(FOLDER)).filter(|i| i.exe.is_file())
    })
}

/// Install the newest release into `dir`, downloaded with DDM's engine (`net`) and counted into
/// `progress`.
pub async fn install_latest(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
) -> Result<Installed, Error> {
    let name = asset().ok_or_else(|| Error::Missing("script runtime for this system".into()))?;
    let client = crate::release_client(net, LATEST_PAGE)?;
    let page = client.head(LATEST_PAGE).send().await?.error_for_status()?;
    let tag = crate::page_tag(page.url())
        .ok_or_else(|| Error::BadRelease(format!("no version in {}", page.url().as_str())))?;
    let version = tag.trim_start_matches('v').to_owned();
    if let Some(current) = installed(dir)
        && !crate::newer(&version, &current.version)
    {
        return Ok(current);
    }
    let url = format!("{DOWNLOADS}/{tag}/{name}");
    let sum = client
        .get(format!("{url}.sha256sum"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let expected =
        published_sum(&sum, name).ok_or_else(|| Error::Missing(format!("checksum for {name}")))?;
    let root = dir.join(FOLDER);
    std::fs::create_dir_all(&root)?;
    // Named by its checksum: one release's cut-off download resumes, never another's.
    let zip = root.join(format!("deno-{}.zip", hex::encode(&expected[..8])));
    crate::fetch_verified(&url, &zip, expected, net, progress).await?;
    let res = unpack(&zip, &root, &version, &url);
    let _ = std::fs::remove_file(&zip);
    let got = make_current(&root, Installed { version, exe: res? })?;
    *OWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    Ok(got)
}

/// The SHA-256 a release publishes beside `file`: `hash  name` on Linux and macOS, PowerShell's
/// list on Windows (`Hash : ABCD…`, `Path : …\name`). It must name that file.
fn published_sum(text: &str, file: &str) -> Option<[u8; 32]> {
    let named = text
        .split(|c: char| c.is_whitespace() || matches!(c, '\\' | '/' | '*'))
        .any(|w| w == file);
    let hash = text
        .split_whitespace()
        .find(|w| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit()))?;
    named.then(|| hex::decode(hash).ok()?.try_into().ok())?
}

/// Take the program out of the release's `zip` into `root/<version>/`.
fn unpack(zip: &Path, root: &Path, version: &str, from: &str) -> Result<PathBuf, Error> {
    use std::io::Read;
    if version.is_empty() || version.contains(['/', '\\', ':']) || version.starts_with('.') {
        return Err(Error::BadRelease(format!("version {version:?}")));
    }
    let program = format!("deno{}", std::env::consts::EXE_SUFFIX);
    let bad = |e: zip::result::ZipError| Error::BadRelease(e.to_string());
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip)?).map_err(bad)?;
    let entry = zip
        .by_name(&program)
        .map_err(|_| Error::Missing(format!("{program} in the build")))?;
    if entry.size() > AT_MOST {
        return Err(Error::BadRelease(format!("{program} is too large")));
    }
    let folder = root.join(version);
    std::fs::create_dir_all(&folder)?;
    let exe = folder.join(&program);
    let mut out = std::fs::File::create(&exe)?;
    std::io::copy(&mut entry.take(AT_MOST), &mut out)?;
    drop(out);
    mark_downloaded(&exe, from);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sites_whose_scripts_must_be_read() {
        for yes in [
            "https://www.youtube.com/watch?v=abc",
            "https://music.youtube.com/playlist?list=x",
            "https://youtu.be/abc",
        ] {
            assert!(needed_for(yes), "{yes}");
        }
        for no in [
            "https://video.example/watch?v=abc",
            "https://notyoutube.com/",
            "https://youtube.com.example/",
            "youtube",
        ] {
            assert!(!needed_for(no), "{no}");
        }
    }

    /// Both of the forms its releases publish; another file's sum is none.
    #[test]
    fn the_sum_beside_the_file() {
        let hash = "96d071a7efe3104f3aab665ea4cfd7be8268a9b0e1ecdb4648b0108da91dd909";
        let want: [u8; 32] = hex::decode(hash).unwrap().try_into().unwrap();
        let unix = format!("{hash}  deno-x86_64-unknown-linux-gnu.zip\n");
        assert_eq!(
            published_sum(&unix, "deno-x86_64-unknown-linux-gnu.zip"),
            Some(want)
        );
        assert_eq!(published_sum(&unix, "deno-x86_64-apple-darwin.zip"), None);
        let windows = format!(
            "\r\nAlgorithm : SHA256\r\nHash      : {}\r\nPath      : C:\\a\\deno\\deno-x86_64-pc-windows-msvc.zip\r\n\r\n",
            hash.to_uppercase()
        );
        assert_eq!(
            published_sum(&windows, "deno-x86_64-pc-windows-msvc.zip"),
            Some(want)
        );
        assert_eq!(published_sum("Not Found", "deno.zip"), None);
        assert!(!LATEST_PAGE.contains("api.github"));
    }

    #[test]
    fn only_the_program_is_unpacked() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("d.zip");
        let program = format!("deno{}", std::env::consts::EXE_SUFFIX);
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in [("../up.txt", "no"), (program.as_str(), "exe")] {
                w.start_file(name, opts).unwrap();
                w.write_all(data.as_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        let root = dir.path().join("deno");
        let exe = unpack(&file, &root, "2.9.9", "https://x/").unwrap();
        assert_eq!(exe, root.join("2.9.9").join(&program));
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "exe");
        assert_eq!(std::fs::read_dir(root.join("2.9.9")).unwrap().count(), 1);
        assert!(unpack(&file, &root, "../2", "https://x/").is_err());
        make_current(
            &root,
            Installed {
                version: "2.9.9".into(),
                exe: exe.clone(),
            },
        )
        .unwrap();
        assert_eq!(installed(dir.path()).map(|i| i.exe), Some(exe));
    }
}
