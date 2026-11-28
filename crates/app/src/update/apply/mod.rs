//! Putting the checked release file in place of this copy, by the kind of copy it is: Windows'
//! setup and zips ([`windows`]), Linux's programs, AppImage and packages ([`linux`]), the Mac's
//! app ([`macos`]); a folder this user can't change through the administrator ([`admin`]); each
//! program it runs bounded ([`run`]). Long (unpacking, copying, programs waited for): never on
//! the window's thread (`super::Job` runs it).

mod admin;
mod linux;
mod macos;
mod run;
mod windows;

use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(feature = "test-update")]
use std::time::{Duration, Instant};

use mdm_tools::update::Install;

use super::job::Shared;
use super::{Failure, Next, Phase, UPDATED, io_failure};

/// Room kept free on the disk beyond what the new files take.
const ROOM_MARGIN: u64 = 32 << 20;

/// The copy being updated: its program, that program's name and its folder.
struct Here {
    exe: PathBuf,
    exe_name: String,
    dir: PathBuf,
}

impl Here {
    fn find() -> Result<Here, Failure> {
        let exe = std::env::current_exe().map_err(|e| Failure::Other(e.to_string()))?;
        let dir = exe
            .parent()
            .ok_or_else(|| Failure::Other("no program folder".into()))?
            .to_owned();
        let exe_name = exe
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(Here { exe, exe_name, dir })
    }
}

/// What follows once the new files are in: `program` started as the updated copy.
fn restart(program: &Path) -> Next {
    let mut cmd = Command::new(program);
    cmd.arg(UPDATED);
    Next::Restart(Box::new(cmd))
}

/// Put `file` (checked) in place of this `install`.
pub(super) fn apply(install: Install, file: &Path, sh: &Shared) -> Result<Next, Failure> {
    let here = Here::find()?;
    match install {
        Install::Installer => windows::setup(file, &here, sh),
        // A portable copy's list and settings (its `data`) stay where they are.
        Install::PortableZip => windows::zip(file, &here, &["data"], sh),
        Install::PlainZip => windows::zip(file, &here, &[], sh),
        Install::TarGz => linux::tar_gz(file, &here, sh),
        Install::AppImage => linux::app_image(file, sh),
        Install::Deb | Install::Rpm => linux::package(install, file, &here, sh),
        Install::Dmg => macos::dmg(file, &here, sh),
        Install::System | Install::Source => Err(Failure::Other(format!(
            "{} can't update itself",
            install.label()
        ))),
    }
}

/// Tests only (feature `test-update`): seconds to wait at `var` (MDM_TEST_UPDATE_HOLD: once
/// the new files go in, "Installing the update..." that can't be stopped; ..._PREPARE_HOLD:
/// while unpacking, which Cancel stops).
#[allow(unused_variables)]
fn test_hold(var: &str, sh: &Shared) {
    #[cfg(feature = "test-update")]
    if let Some(secs) = std::env::var(var).ok().and_then(|s| s.parse::<u64>().ok()) {
        let until = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < until && !(sh.phase().cancellable() && sh.stopped()) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Into the point of no return (`phase`), unless Cancel came first.
pub(super) fn no_return(sh: &Shared, phase: Phase) -> Result<(), Failure> {
    if sh.enter(phase) {
        test_hold("MDM_TEST_UPDATE_HOLD", sh);
        Ok(())
    } else {
        Err(Failure::Cancelled)
    }
}

/// `dir`'s stage for new files ([`mdm_tools::update::STAGE`]), empty.
fn fresh_stage(dir: &Path) -> Result<PathBuf, Failure> {
    let stage = dir.join(mdm_tools::update::STAGE);
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage).map_err(|e| io_failure(&e, e.to_string()))?;
    Ok(stage)
}

fn drop_stage(stage: &Path) {
    let _ = std::fs::remove_dir_all(stage);
}

/// `new` when it holds the program `exe_name` (a release whose archive lacks it is refused
/// before anything changes).
fn has_program(new: PathBuf, exe_name: &str) -> Result<PathBuf, Failure> {
    if new.join(exe_name).is_file() {
        Ok(new)
    } else {
        Err(Failure::Incomplete(exe_name.to_owned()))
    }
}

/// Whether `need` bytes fit in `free`, with room to spare.
pub fn fits(need: u64, free: u64) -> bool {
    free >= need.saturating_add(ROOM_MARGIN)
}

/// Room for `need` bytes on `dir`'s disk (not checked when the system can't tell).
fn room(dir: &Path, need: u64) -> Result<(), Failure> {
    match mdm_engine::disk::volume_of(dir) {
        Some(v) if !fits(need, v.free) => Err(Failure::NoSpace {
            needed: Some(need.saturating_add(ROOM_MARGIN)),
            free: Some(v.free),
        }),
        _ => Ok(()),
    }
}

/// `file`'s size, else 0.
fn size_of(file: &Path) -> u64 {
    std::fs::metadata(file).map_or(0, |m| m.len())
}

/// `name`'s full path when a folder of PATH has it.
fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_kept_on_the_disk() {
        assert!(fits(100 << 20, 200 << 20));
        assert!(!fits(100 << 20, 120 << 20));
        assert!(!fits(u64::MAX, u64::MAX - 1));
    }
}
