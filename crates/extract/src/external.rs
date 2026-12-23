//! 7z and RAR through 7-Zip, run as its own program (#37): UnRAR's licence forbids using its
//! code in a GPL program, so DDM never links it, and 7z's decoder isn't built in either (it cost
//! about 1 MB). 7-Zip writes into the staging folder, held to the same limits as our own
//! extraction while it runs ([`supervise`]); what it wrote is then checked as our own entries
//! are ([`safe::check_tree`]) before anything is moved into place.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use crate::Error;
use crate::safe::{self, Writer};
use crate::supervise;

/// 7-Zip's program, the first there of [`places`].
pub fn find_7zip() -> Option<PathBuf> {
    places(|var| std::env::var_os(var))
        .into_iter()
        .find(|p| p.is_file())
}

/// Where 7-Zip's program may be, best first (`var` reads an environment variable): its own
/// install folders on Windows, then `7zz`, `7z` or `7za` in the PATH's folders (Linux and macOS
/// packages name it so). A folder of the PATH that isn't a whole path (`.`) is passed over: it
/// means whichever folder DDM was started in.
fn places(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for dir in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(&var)
        {
            places.push(PathBuf::from(dir).join("7-Zip").join("7z.exe"));
        }
    }
    let names: &[&str] = if cfg!(windows) {
        &["7z.exe", "7za.exe"]
    } else {
        &["7zz", "7z", "7za"]
    };
    if let Some(path) = var("PATH") {
        for dir in std::env::split_paths(&path) {
            places.extend(names.iter().map(|n| dir.join(n)));
        }
    }
    places.retain(|p| p.is_absolute());
    places
}

/// The program to start for `tool`. With a password to hand in, on Linux, in a session without a
/// terminal (`setsid`, of every distribution): an older 7-Zip there asks for it on the terminal
/// DDM was started from, when there is one, and would wait for an answer nobody gives.
fn program(tool: &Path, password: bool) -> Command {
    if cfg!(target_os = "linux") && password {
        let setsid = ["/usr/bin/setsid", "/bin/setsid"]
            .into_iter()
            .map(Path::new)
            .find(|p| p.is_file());
        if let Some(setsid) = setsid {
            let mut cmd = Command::new(setsid);
            cmd.arg(tool);
            return cmd;
        }
    }
    Command::new(tool)
}

/// 7-Zip's command for `archive`, whole paths both, its output into `root`, which is also the
/// folder it runs in (DDM's own and empty, never the one DDM was started in). A password is
/// asked for and goes in on its standard input: a command line can be read by every program on
/// the computer. Without one, an empty `-p`: it then fails at once on an encrypted archive
/// instead of asking.
fn command(tool: &Path, archive: &Path, root: &Path, password: bool) -> Command {
    let mut cmd = program(tool, password);
    // `-scc`: what it reads and writes (the password, its errors) is UTF-8, not the console's own
    // alphabet, in which a password with other letters would be wrong.
    cmd.args(["x", "-y", "-bso0", "-bsp0", "-sccUTF-8"]);
    if !password {
        cmd.arg("-p");
    }
    let mut out = std::ffi::OsString::from("-o");
    out.push(root);
    cmd.arg(out).arg("--").arg(archive).current_dir(root);
    cmd
}

pub fn extract(
    tool: &Path,
    archive: &Path,
    w: &mut Writer,
    password: Option<&str>,
) -> Result<(), Error> {
    let root = std::path::absolute(w.root())?;
    let archive = std::path::absolute(archive)?;
    let cmd = command(tool, &archive, &root, password.is_some());
    // The password is never logged.
    tracing::info!("extract: {} x {}", tool.display(), archive.display());
    let limits = w.limits();
    let mut written = 0;
    let (status, errors) = supervise::run(cmd, password, w.cancel(), &mut || {
        written = supervise::weigh(&root, limits)?.0;
        safe::room_left(&root)
    })?;
    if !status.success() {
        return Err(why(&errors.to_lowercase(), password.is_some()));
    }
    for (name, why) in safe::check_tree(&root, limits.depth)? {
        w.skip(&name, why);
    }
    w.wrote(written);
    Ok(())
}

/// 7-Zip's own test of `archive`: every file in it read and compared with its checksum, nothing
/// written. It doesn't say where the damage is.
pub fn test(
    tool: &Path,
    archive: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<crate::Checked, Error> {
    let archive = std::path::absolute(archive)?;
    let mut cmd = program(tool, false);
    // An empty password: it fails at once on an encrypted archive instead of asking.
    cmd.args(["t", "-y", "-bso0", "-bsp0", "-sccUTF-8", "-p", "--"])
        .arg(&archive);
    // In its own folder, never the one DDM was started in.
    if let Some(own) = tool.parent().filter(|d| d.is_absolute()) {
        cmd.current_dir(own);
    }
    tracing::info!("check: {} t {}", tool.display(), archive.display());
    let (status, errors) = supervise::run(cmd, None, cancel, &mut || Ok(()))?;
    if status.success() {
        return Ok(crate::Checked::Whole);
    }
    match why(&errors.to_lowercase(), false) {
        Error::NeedsPassword | Error::WrongPassword => Ok(crate::Checked::Untested),
        Error::Damaged(why) => {
            tracing::info!("check: {why}");
            Ok(crate::Checked::Damaged(Vec::new()))
        }
        e => Err(e),
    }
}

/// Why 7-Zip failed, from its error output (in lower case).
fn why(errors: &str, password: bool) -> Error {
    if errors.contains("wrong password") || errors.contains("encrypted") {
        if password {
            Error::WrongPassword
        } else {
            Error::NeedsPassword
        }
    } else if errors.contains("missing volume") || errors.contains("unexpected end of archive") {
        Error::MissingVolume(0)
    } else {
        Error::Damaged(
            errors
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("7-Zip failed")
                .trim()
                .to_owned(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    /// 7-Zip's own folder comes before the PATH, whose folders count only as whole paths.
    #[test]
    fn it_is_looked_for_in_its_own_folder_first() {
        let here = std::env::current_dir().unwrap();
        let tools = here.join("tools");
        let path = std::env::join_paths([Path::new("."), Path::new("bin"), &tools]).unwrap();
        let var = |v: &str| match v {
            "ProgramFiles" => Some(OsString::from(here.join("Programs"))),
            "PATH" => Some(path.clone()),
            _ => None,
        };
        let found = places(var);
        assert!(found.iter().all(|p| p.is_absolute()), "{found:?}");
        if cfg!(windows) {
            assert_eq!(found[0], here.join("Programs").join("7-Zip").join("7z.exe"));
            assert_eq!(found[1], tools.join("7z.exe"));
        } else {
            assert_eq!(found[0], tools.join("7zz"));
        }
        assert!(places(|_| None).is_empty());
    }

    /// The password is on no command line, with one or without.
    #[test]
    fn its_command_line_never_holds_the_password() {
        let (tool, archive) = (Path::new("7z"), Path::new("a.7z"));
        let args = |password| -> Vec<String> {
            command(tool, archive, Path::new("out"), password)
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert!(!args(true).iter().any(|a| a.starts_with("-p")));
        // None to give: said at once, or it would wait for one.
        assert!(args(false).contains(&"-p".to_owned()));
        assert!(args(true).contains(&"-oout".to_owned()));
    }
}
