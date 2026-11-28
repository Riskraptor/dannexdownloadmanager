//! A copy in a folder this user can't change: the swap made by the administrator, through the
//! system's password prompt (pkexec on Linux, AppleScript's on macOS), all or nothing.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use super::super::job::Shared;
use super::super::{ADMIN_LIMIT, Failure, Phase};
use super::on_path;
use super::run::{Ran, run_bounded};

/// What the system's password prompt came to, from its program's exit.
#[derive(Debug, PartialEq)]
pub enum Admin {
    Done,
    /// The person closed the prompt.
    Declined,
    /// It couldn't ask (Linux: no polkit agent).
    CantAsk,
    /// What ran after it failed.
    Failed,
}

/// pkexec's exit (126: the prompt closed; 127: it couldn't ask), or macOS' osascript's (the
/// person's Cancel is AppleScript's error -128).
pub fn admin_outcome(macos: bool, code: Option<i32>, stderr: &str) -> Admin {
    match (macos, code) {
        (_, Some(0)) => Admin::Done,
        (true, _) if stderr.contains("-128") => Admin::Declined,
        (false, Some(126)) => Admin::Declined,
        (false, Some(127)) => Admin::CantAsk,
        _ => Admin::Failed,
    }
}

/// A swap the administrator makes, for a copy in a folder this user can't change.
#[derive(Debug)]
pub enum Elevated<'a> {
    /// Folder `new` copied in place of folder `target`, which is renamed aside then removed; with
    /// `keep_extra`, the target's own files the release lacks are kept (a folder of programs,
    /// someone's own file in it), except what an update leaves behind and the former names.
    Folder {
        new: &'a Path,
        target: &'a Path,
        keep_extra: bool,
    },
    /// File `new` copied in place of `target`, runnable.
    File { new: &'a Path, target: &'a Path },
}

impl Elevated<'_> {
    fn target(&self) -> &Path {
        match self {
            Elevated::Folder { target, .. } | Elevated::File { target, .. } => target,
        }
    }

    /// The shell script (POSIX `sh`) that makes the swap, given its paths as `$1` and `$2`: all
    /// or nothing, as [`mdm_tools::update::swap_in`] is (the old copy put back if the new one
    /// can't take its place).
    pub fn script(&self) -> String {
        match self {
            Elevated::Folder { keep_extra, .. } => {
                let mut s = String::from(
                    "set -u\nsrc=$1\ndst=$2\nnew=\"$dst.ddm-update-new\"\nold=\"$dst.ddm-update-old\"\n\
                     rm -rf \"$new\" \"$old\" || exit 3\n\
                     cp -R \"$src\" \"$new\" || { rm -rf \"$new\"; exit 4; }\n",
                );
                if *keep_extra {
                    s.push_str("cp -Rn \"$dst/.\" \"$new/\" 2>/dev/null\n");
                    s.push_str(
                        "find \"$new\" \\( -name '*.old' -o -name '.ddm-update-*' \\) -prune -exec rm -rf {} + 2>/dev/null\n",
                    );
                    for f in mdm_tools::update::FORMER_FILES {
                        s.push_str(&format!("rm -f \"$new/{f}\"\n"));
                    }
                }
                s.push_str(
                    "mv \"$dst\" \"$old\" || { rm -rf \"$new\"; exit 5; }\n\
                     if mv \"$new\" \"$dst\"; then rm -rf \"$old\"; exit 0; fi\n\
                     mv \"$old\" \"$dst\"\nexit 6\n",
                );
                s
            }
            Elevated::File { .. } => "set -u\nnew=\"$2.ddm-update-new\"\n\
                 cp \"$1\" \"$new\" && chmod 755 \"$new\" || { rm -f \"$new\"; exit 4; }\n\
                 mv -f \"$new\" \"$2\" || { rm -f \"$new\"; exit 6; }\n"
                .to_owned(),
        }
    }

    /// The script's `$1` and `$2`.
    fn args(&self) -> [OsString; 2] {
        match self {
            Elevated::Folder { new, target, .. } | Elevated::File { new, target } => {
                [new.as_os_str().to_owned(), target.as_os_str().to_owned()]
            }
        }
    }

    /// Linux: the command that runs it as the administrator, through polkit's prompt.
    pub fn pkexec(&self, pkexec: &Path) -> Vec<OsString> {
        let mut argv: Vec<OsString> = vec![
            pkexec.as_os_str().to_owned(),
            "/bin/sh".into(),
            "-c".into(),
            self.script().into(),
            "sh".into(),
        ];
        argv.extend(self.args());
        argv
    }

    /// macOS: the command that runs it as the administrator, through the system's prompt
    /// (AppleScript's `do shell script … with administrator privileges`, each part quoted by
    /// AppleScript itself).
    pub fn osascript(&self) -> Vec<OsString> {
        let mut argv: Vec<OsString> = [
            "osascript",
            "-e",
            "on run argv",
            "-e",
            "do shell script \"/bin/sh -c \" & quoted form of (item 1 of argv) & \" sh \" & quoted form of (item 2 of argv) & \" \" & quoted form of (item 3 of argv) with administrator privileges",
            "-e",
            "end run",
        ]
        .iter()
        .map(OsString::from)
        .collect();
        argv.push(self.script().into());
        argv.extend(self.args());
        argv
    }
}

/// Make the swap `e` as the administrator: pkexec on Linux, the system's prompt on macOS.
pub(super) fn elevated(sh: &Shared, e: &Elevated) -> Result<(), Failure> {
    let macos = cfg!(target_os = "macos");
    let argv = if macos {
        e.osascript()
    } else {
        match on_path("pkexec") {
            Some(p) => e.pkexec(&p),
            None => return Err(Failure::NoAccess(e.target().to_owned())),
        }
    };
    if !sh.enter(Phase::Authorizing) {
        return Err(Failure::Cancelled);
    }
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    match run_bounded(&mut cmd, ADMIN_LIMIT, &|| false) {
        Ran::Exited(code, err) => match admin_outcome(macos, code, &err) {
            Admin::Done => Ok(()),
            Admin::Declined => Err(Failure::Declined),
            Admin::CantAsk => Err(Failure::NoAccess(e.target().to_owned())),
            Admin::Failed => Err(Failure::ToolFailed(format!("{code:?}: {}", err.trim()))),
        },
        Ran::TimedOut => Err(Failure::TooSlow),
        Ran::Stopped => Err(Failure::Cancelled),
        Ran::Failed(e) => Err(Failure::ToolFailed(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The administrator's swap: all or nothing, its paths given as arguments, the former names
    /// and an update's leftovers not carried over.
    #[test]
    fn the_administrators_swap_is_all_or_nothing() {
        let folder = Elevated::Folder {
            new: Path::new("/home/u/.local/share/x/updates/unpacked/DDM"),
            target: Path::new("/opt/DDM"),
            keep_extra: true,
        };
        let s = folder.script();
        assert!(s.contains("cp -R \"$src\" \"$new\" || { rm -rf \"$new\"; exit 4; }"));
        assert!(s.contains("mv \"$dst\" \"$old\" || { rm -rf \"$new\"; exit 5; }"));
        assert!(s.contains("if mv \"$new\" \"$dst\"; then rm -rf \"$old\"; exit 0; fi"));
        assert!(s.contains("mv \"$old\" \"$dst\"\nexit 6"));
        assert!(s.contains("rm -f \"$new/extension/mdm-firefox.xpi\""));
        // No path inside the script itself.
        assert!(!s.contains("/opt/DDM") && !s.contains("unpacked"));
        let argv: Vec<String> = folder
            .pkexec(Path::new("/usr/bin/pkexec"))
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(argv[..3], ["/usr/bin/pkexec", "/bin/sh", "-c"]);
        assert_eq!(argv[4], "sh");
        assert_eq!(
            argv[5..],
            ["/home/u/.local/share/x/updates/unpacked/DDM", "/opt/DDM"]
        );
        let app = Elevated::Folder {
            new: Path::new("/Users/u/x/Dannex Download Manager.app"),
            target: Path::new("/Applications/Dannex Download Manager.app"),
            keep_extra: false,
        };
        assert!(!app.script().contains("cp -Rn"));
        let osa: Vec<String> = app
            .osascript()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(osa[0], "osascript");
        assert!(osa[4].contains("with administrator privileges"));
        assert!(osa[4].contains("quoted form of (item 1 of argv)"));
        // After the script: item 2 the new app, item 3 the one it replaces.
        assert_eq!(osa[8], "/Users/u/x/Dannex Download Manager.app");
        assert_eq!(osa[9], "/Applications/Dannex Download Manager.app");
        let file = Elevated::File {
            new: Path::new("/tmp/x.AppImage"),
            target: Path::new("/opt/apps/DDM.AppImage"),
        };
        assert!(file.script().contains("chmod 755"));
        assert!(file.script().contains("mv -f \"$new\" \"$2\""));
    }

    #[test]
    fn the_password_prompt_says_how_it_ended() {
        assert_eq!(admin_outcome(false, Some(0), ""), Admin::Done);
        assert_eq!(admin_outcome(false, Some(126), ""), Admin::Declined);
        assert_eq!(admin_outcome(false, Some(127), ""), Admin::CantAsk);
        assert_eq!(admin_outcome(false, Some(6), ""), Admin::Failed);
        assert_eq!(
            admin_outcome(true, Some(1), "execution error: User canceled. (-128)"),
            Admin::Declined
        );
        assert_eq!(
            admin_outcome(true, Some(1), "something else"),
            Admin::Failed
        );
    }
}
