//! The small pictures over the seek bar (`controls/peek.lua`): what the film shows where the
//! pointer is. DDM's converter takes one, the nearest whole picture of the file, straight from the
//! disk: never through DDM's server, so a look ahead never asks a torrent for other pieces than
//! the player's. One at a time below normal priority, the newest asked first: a pointer moving
//! along the bar leaves the places it passed. They are raw pixels in a folder of this player's
//! own (`player/peek/<its own>`), which goes as it closes.

use super::*;

/// The longest one may take (a broken file never holds the next ones up).
const LIMIT: Duration = Duration::from_secs(6);
/// As large as it may be asked for.
const MOST: u32 = 800;

/// A picture asked for.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Want {
    /// The controls' own: which file it is for, and the place as they wrote it.
    pub turn: String,
    pub key: String,
    pub at: f64,
    pub w: u32,
    pub h: u32,
}

/// What came of it: the file it is in, or none now.
#[derive(Debug)]
pub(super) struct Made {
    pub want: Want,
    pub path: Option<PathBuf>,
}

/// What the controls ask ("ddm-peek", the file's turn, seconds, width, height).
pub(super) fn asked(words: &[String]) -> Option<Want> {
    let [_, turn, key, w, h, ..] = words else {
        return None;
    };
    let size = |s: &str| s.parse::<u32>().ok().filter(|n| (2..=MOST).contains(n));
    Some(Want {
        turn: turn.clone(),
        key: key.clone(),
        at: key.parse::<f64>().ok().filter(|t| (0.0..1e6).contains(t))?,
        w: size(w)?,
        h: size(h)?,
    })
}

/// Whether the parts on the disk (`parts`, 0..1 of the file) hold what a picture at `at` of it
/// needs: the file's two ends (its index is in one of them) and some around the place itself (a
/// film's bytes don't follow its seconds exactly).
pub(super) fn there(parts: &[(f64, f64)], at: f64) -> bool {
    const AROUND: f64 = 0.02;
    let has = |from: f64, to: f64| parts.iter().any(|(a, b)| *a <= from && *b >= to);
    has(0.0, 0.0) && has(1.0, 1.0) && has((at - AROUND).max(0.0), (at + AROUND).min(1.0))
}

/// The pictures' thread: told what to make, it answers through what came with it.
pub(super) struct Peeks {
    wants: std::sync::mpsc::Sender<(Want, PathBuf)>,
}

impl Peeks {
    /// Started the first time one is asked for; they go in a folder of `home`, `say` takes each
    /// answer.
    pub(super) fn start(home: PathBuf, say: impl Fn(Made) + Send + 'static) -> Peeks {
        let (wants, rx) = std::sync::mpsc::channel::<(Want, PathBuf)>();
        crate::launch::spawn("player-peek", move || {
            forget_old(&home);
            let dir = home.join(hex::encode(rand::random::<[u8; 6]>()));
            let exe = converter();
            let mut n = 0u32;
            while let Ok(mut next) = rx.recv() {
                // The newest only.
                while let Ok(newer) = rx.try_recv() {
                    next = newer;
                }
                let (want, file) = next;
                n += 1;
                let path = exe
                    .as_deref()
                    .filter(|_| crate::lowmem::short().is_none())
                    .and_then(|exe| take(exe, &file, &want, &dir, n));
                say(Made { want, path });
            }
            let _ = std::fs::remove_dir_all(&dir);
        });
        Peeks { wants }
    }

    pub(super) fn want(&self, want: Want, file: PathBuf) {
        let _ = self.wants.send((want, file));
    }
}

/// DDM's converter, as it is installed.
fn converter() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(exe) = std::env::var_os("MDM_TEST_FFMPEG") {
        return Some(exe.into());
    }
    mdm_tools::tools_dir()
        .and_then(|d| mdm_tools::ffmpeg::installed(&d))
        .map(|i| i.exe)
}

/// What players that never closed (the system went down) left in `home`, a day later.
fn forget_old(home: &Path) {
    let Ok(list) = std::fs::read_dir(home) else {
        return;
    };
    for e in list.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|d| d > Duration::from_secs(86_400)));
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// One picture of `file`, written in `dir` as the player shows it: rows of blue, green, red,
/// alpha.
fn take(exe: &Path, file: &Path, want: &Want, dir: &Path, n: u32) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let out = dir.join(format!("{n}.bgra"));
    let mut cmd = Command::new(exe);
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y"]);
    // The whole picture at or before the place: nothing between is decoded (a second and more in
    // a large film).
    cmd.args(["-skip_frame", "nokey", "-noaccurate_seek", "-ss"])
        .arg(format!("{:.2}", want.at))
        .arg("-i")
        .arg(file);
    cmd.args(["-map", "0:V:0", "-an", "-sn", "-dn", "-frames:v", "1"]);
    cmd.args(["-threads", "2", "-vf"]).arg(format!(
        "scale={}:{}:flags=fast_bilinear,format=bgra",
        want.w, want.h
    ));
    cmd.args(["-f", "rawvideo"]).arg(&out);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS.
        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    let ran = crate::launch::run_for(&mut cmd, LIMIT);
    let whole =
        std::fs::metadata(&out).is_ok_and(|m| m.len() == u64::from(want.w) * u64::from(want.h) * 4);
    if ran == crate::launch::Ran::Done && whole {
        return Some(out);
    }
    let _ = std::fs::remove_file(&out);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn what_the_controls_ask() {
        let w = asked(&words("ddm-peek 3 125.5 208 116")).unwrap();
        assert_eq!((w.turn.as_str(), w.at, w.w, w.h), ("3", 125.5, 208, 116));
        for no in [
            "ddm-peek",
            "ddm-peek 3 125.5 208",
            "ddm-peek 3 x 208 116",
            "ddm-peek 3 NaN 208 116",
            "ddm-peek 3 -4 208 116",
            "ddm-peek 3 5 0 116",
            "ddm-peek 3 5 90000 116",
        ] {
            assert_eq!(asked(&words(no)), None, "{no}");
        }
    }

    #[test]
    fn only_what_is_on_the_disk_is_looked_at() {
        assert!(there(&[(0.0, 1.0)], 0.5));
        assert!(there(&[(0.0, 1.0)], 0.0) && there(&[(0.0, 1.0)], 1.0));
        let some = [(0.0, 0.3), (0.6, 0.7), (0.98, 1.0)];
        assert!(there(&some, 0.1) && there(&some, 0.65));
        assert!(!there(&some, 0.29), "too near what isn't there");
        assert!(!there(&some, 0.5));
        // Its index may be at its end, which isn't there.
        assert!(!there(&[(0.0, 0.9)], 0.5));
        assert!(!there(&[], 0.5));
    }
}
