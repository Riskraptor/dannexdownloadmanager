//! What a helper finds around it: the PATH folders it can walk (#508) and the JavaScript runtime
//! yt-dlp is told about (#360).

use super::*;

/// The file named `name` (`name.exe` on Windows) in one of `dirs`.
fn program_in(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    dirs.iter().map(|d| d.join(&file)).find(|p| p.is_file())
}

/// Node.js from nvm (`~/.nvm/versions/node/<version>/bin/node`), the newest name first: a program
/// started from the desktop doesn't have nvm's folders on its PATH (#360).
fn nvm_node(home: &Path) -> Option<PathBuf> {
    let mut versions: Vec<PathBuf> = std::fs::read_dir(home.join(".nvm/versions/node"))
        .ok()?
        .flatten()
        .map(|e| e.path().join("bin"))
        .collect();
    versions.sort();
    versions.reverse();
    program_in(&versions, "node")
}

/// What yt-dlp should be told about JavaScript (#360, #352, #351): YouTube's formats need a
/// runtime, and yt-dlp looks for Deno alone unless told of another. Deno found: nothing to say.
/// Else Node.js or Bun, if there is one.
pub(super) fn js_runtime(dirs: &[PathBuf], home: Option<&Path>) -> Option<(&'static str, PathBuf)> {
    if program_in(dirs, "deno").is_some() {
        return None;
    }
    program_in(dirs, "node")
        .or_else(|| home.and_then(nvm_node))
        .map(|p| ("node", p))
        .or_else(|| program_in(dirs, "bun").map(|p| ("bun", p)))
}

/// The folders of `path` (a PATH value) a helper can walk, in their order (#508): yt-dlp looks
/// through the PATH folders, and one Windows refused to open ("[WinError 448] The path cannot be
/// traversed because it contains an untrusted mount point": a junction Redirection Guard
/// doesn't trust) ended the look-up. A folder DDM can't open (gone, refused, not a folder) is
/// left out, and so is a relative one; one reached through a junction or link is given as the folder it leads to, so the
/// helper crosses no mount point on its way, even when Windows holds the helper to stricter
/// rules than DDM. Every other folder stays as it was written.
///
/// On Linux and macOS the package managers' folders follow, when the PATH lacks them (#659): a
/// helper found there ([`crate::system`]) looks there for its own tools too (yt-dlp for Deno
/// and ffmpeg), even when DDM was opened from Finder, whose PATH has no Homebrew.
pub(super) fn usable_dirs(path: &std::ffi::OsStr) -> Vec<PathBuf> {
    #[allow(unused_mut)]
    let mut dirs: Vec<PathBuf> = std::env::split_paths(path)
        .filter_map(|dir| usable_dir(&dir))
        .collect();
    #[cfg(unix)]
    for extra in crate::system::PACKAGE_DIRS.map(PathBuf::from) {
        if !dirs.contains(&extra)
            && let Some(dir) = usable_dir(&extra)
        {
            dirs.push(dir);
        }
    }
    dirs
}

fn usable_dir(dir: &Path) -> Option<PathBuf> {
    // An empty or relative entry names no fixed place, only whatever folder a program runs in.
    if !dir.is_absolute() || !std::fs::metadata(dir).ok()?.is_dir() {
        return None;
    }
    // Only Windows refuses mount points (Redirection Guard); elsewhere a link is just followed.
    #[cfg(windows)]
    if dir.ancestors().any(reparse_point)
        && let Ok(real) = std::fs::canonicalize(dir)
    {
        return Some(without_verbatim(real));
    }
    Some(dir.to_owned())
}

/// A junction, a link or a mounted volume's folder.
#[cfg(windows)]
pub(super) fn reparse_point(p: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    std::fs::symlink_metadata(p)
        .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}

/// `\\?\C:\x` as `C:\x` and `\\?\UNC\server\share` as `\\server\share`, the way PATH writes
/// them (`canonicalize` gives the long forms).
#[cfg(windows)]
fn without_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => p.clone(),
    }
}

/// The PATH a helper gets ([`usable_dirs`] of `path`); `None` when it can't be written back
/// (then it's left as it was).
pub(super) fn child_path(path: &std::ffi::OsStr) -> Option<std::ffi::OsString> {
    std::env::join_paths(usable_dirs(path)).ok()
}

/// Give `cmd` the PATH of [`child_path`]: of the one it was given, else of DDM's own. Every
/// helper starts here ([`spawn`]), and ffmpeg, started by yt-dlp, inherits it.
pub(super) fn with_usable_path(cmd: &mut Command) {
    let is_path = |k: &std::ffi::OsStr| {
        if cfg!(windows) {
            k.eq_ignore_ascii_case("PATH")
        } else {
            k == "PATH"
        }
    };
    let path = match cmd.get_envs().find(|(k, _)| is_path(k)) {
        Some((_, Some(given))) => given.to_owned(),
        Some((_, None)) => return,
        None => match std::env::var_os("PATH") {
            Some(own) => own,
            None => return,
        },
    };
    if let Some(usable) = child_path(&path) {
        cmd.env("PATH", usable);
    }
}

/// Whether this computer has a JavaScript runtime of its own, and `--js-runtimes` for its
/// Node.js or Bun, looked for once in the PATH folders a helper gets ([`usable_dirs`]): a
/// node.exe behind a junction is named by its real folder.
fn of_this_computer() -> &'static (bool, Vec<String>) {
    static FOUND: std::sync::OnceLock<(bool, Vec<String>)> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| {
        let dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| usable_dirs(&p))
            .unwrap_or_default();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        match js_runtime(&dirs, home.as_deref()) {
            Some((name, path)) => (true, js_runtime_is(name, &path)),
            None => (program_in(&dirs, "deno").is_some(), Vec::new()),
        }
    })
}

fn js_runtime_is(name: &str, path: &Path) -> Vec<String> {
    vec![
        "--js-runtimes".to_owned(),
        format!("{name}:{}", path.display()),
    ]
}

/// Whether this computer has a JavaScript runtime of its own.
pub(crate) fn has_js_runtime() -> bool {
    of_this_computer().0
}

/// What yt-dlp is told of it; of DDM's own ([`crate::scripts`]) where there is none.
pub(super) fn js_runtime_args() -> Vec<String> {
    match of_this_computer() {
        (true, args) => args.clone(),
        (false, _) => crate::scripts::own_program()
            .map(|p| js_runtime_is("deno", &p))
            .unwrap_or_default(),
    }
}
