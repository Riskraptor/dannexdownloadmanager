//! macOS: the app copied out of the release's disk image and swapped with the running one (a
//! rename each, the old one back if the new can't take its place); in an Applications folder
//! this user can't change, by the administrator.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use mdm_tools::update as tools;

use super::super::job::Shared;
use super::super::{Failure, Next, Phase, TOOL_LIMIT, UPDATED, folder, io_failure};
use super::admin::{Elevated, elevated};
use super::run::{Ran, run_bounded};
use super::{Here, no_return, room, size_of};

/// The .dmg's app in place of this one, then `open -n` starts it.
pub(super) fn dmg(file: &Path, here: &Here, sh: &Shared) -> Result<Next, Failure> {
    let bundle = tools::app_bundle(&here.exe)
        .ok_or_else(|| Failure::Other("not in an app bundle".into()))?;
    let base = folder().ok_or_else(|| Failure::Other("no data folder".into()))?;
    let name = bundle
        .file_name()
        .ok_or_else(|| Failure::Other("no app name".into()))?
        .to_owned();
    let parent = bundle.parent().unwrap_or(Path::new("/")).to_owned();
    let local = tools::writable(&parent);
    // Beside the app when its folder can be changed (a rename then swaps them), else in DDM's
    // own folder for the administrator to copy.
    let staged = if local {
        bundle.with_extension("app.new")
    } else {
        base.join(&name)
    };
    room(
        if local { &parent } else { &base },
        size_of(file).saturating_mul(3),
    )?;
    copy_from_image(file, &base.join("mount"), &name, &staged, sh)?;
    let program = staged.join("Contents").join("MacOS").join(&here.exe_name);
    if !program.is_file() {
        let _ = std::fs::remove_dir_all(&staged);
        return Err(Failure::Incomplete(here.exe_name.clone()));
    }
    if local {
        if let Err(f) = no_return(sh, Phase::Replacing) {
            let _ = std::fs::remove_dir_all(&staged);
            return Err(f);
        }
        // The running app is renamed aside (removed on the next start), the new one takes its
        // place; the old one comes back if that fails.
        let old = bundle.with_extension("app.old");
        let _ = std::fs::remove_dir_all(&old);
        std::fs::rename(&bundle, &old).map_err(|e| {
            let _ = std::fs::remove_dir_all(&staged);
            io_failure(&e, e.to_string())
        })?;
        if let Err(e) = std::fs::rename(&staged, &bundle) {
            let back = std::fs::rename(&old, &bundle);
            let _ = std::fs::remove_dir_all(&staged);
            return Err(match back {
                Ok(()) => io_failure(&e, e.to_string()),
                Err(_) => Failure::Broken(bundle),
            });
        }
    } else {
        let swapped = elevated(
            sh,
            &Elevated::Folder {
                new: &staged,
                target: &bundle,
                keep_extra: false,
            },
        );
        let _ = std::fs::remove_dir_all(&staged);
        swapped?;
    }
    let mut cmd = Command::new("open");
    cmd.arg("-n").arg(&bundle).args(["--args", UPDATED]);
    Ok(Next::Restart(Box::new(cmd)))
}

/// The app `name` copied out of disk image `dmg` (attached at `mount`, read-only, not shown in
/// Finder) to `to`, without the download's quarantine: the release's signed checksum list
/// vouched for it, as DDM's own update. Every program bounded; the image is detached whatever
/// happens.
fn copy_from_image(
    dmg: &Path,
    mount: &Path,
    name: &std::ffi::OsStr,
    to: &Path,
    sh: &Shared,
) -> Result<(), Failure> {
    let _ = std::fs::create_dir_all(mount);
    // An image left attached by a run that stopped half-way.
    force_detach(mount);
    let mut attach = Command::new("hdiutil");
    attach
        .args([
            "attach",
            "-nobrowse",
            "-readonly",
            "-noverify",
            "-mountpoint",
        ])
        .arg(mount)
        .arg(dmg);
    match run_bounded(&mut attach, TOOL_LIMIT, &|| sh.stopped()) {
        Ran::Exited(Some(0), _) => {}
        Ran::Stopped => return Err(Failure::Cancelled),
        Ran::TimedOut => return Err(Failure::TooSlow),
        other => return Err(Failure::ToolFailed(format!("hdiutil attach: {other:?}"))),
    }
    let _ = std::fs::remove_dir_all(to);
    let mut ditto = Command::new("ditto");
    ditto.arg("--noqtn").arg(mount.join(name)).arg(to);
    let copied = run_bounded(&mut ditto, TOOL_LIMIT, &|| sh.stopped());
    let mut detach = Command::new("hdiutil");
    detach.arg("detach").arg(mount);
    if !matches!(
        run_bounded(&mut detach, Duration::from_secs(60), &|| false),
        Ran::Exited(Some(0), _)
    ) {
        force_detach(mount);
    }
    match copied {
        Ran::Exited(Some(0), _) => Ok(()),
        other => {
            let _ = std::fs::remove_dir_all(to);
            Err(match other {
                Ran::Stopped => Failure::Cancelled,
                Ran::TimedOut => Failure::TooSlow,
                other => Failure::ToolFailed(format!("ditto: {other:?}")),
            })
        }
    }
}

/// `hdiutil detach -force mount`, bounded.
fn force_detach(mount: &Path) {
    let _ = run_bounded(
        Command::new("hdiutil")
            .arg("detach")
            .arg("-force")
            .arg(mount),
        Duration::from_secs(30),
        &|| false,
    );
}
