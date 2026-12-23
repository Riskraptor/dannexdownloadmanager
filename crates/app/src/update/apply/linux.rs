//! Linux: the .tar.gz's programs (swapped in their folder, or by the administrator in one this
//! user can't change), the AppImage (its file swapped), and the .deb and .rpm (the system's
//! package tool, through its password prompt).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use mdm_tools::update::{self as tools, Install};

use super::super::cut;
use super::super::job::Shared;
use super::super::{ADMIN_LIMIT, Failure, Next, Phase, TOOL_LIMIT, folder, io_failure};
use super::admin::{Admin, Elevated, admin_outcome, elevated};
use super::run::{Ran, run_bounded};
use super::{
    Here, drop_stage, fresh_stage, has_program, no_return, on_path, restart, room, size_of,
    test_hold,
};

/// The .tar.gz: unpacked beside the programs and swapped in all or nothing; in a folder this
/// user can't change (/opt), unpacked in DDM's own folder and swapped by the administrator.
pub(super) fn tar_gz(file: &Path, here: &Here, sh: &Shared) -> Result<Next, Failure> {
    let dir = &here.dir;
    let need = size_of(file).saturating_mul(3);
    if tools::writable(dir) {
        room(dir, need)?;
        let stage = fresh_stage(dir)?;
        let new = untar(file, &stage, sh)
            .and_then(|_| has_program(tools::single_folder(&stage), &here.exe_name));
        let new = new.inspect_err(|_| drop_stage(&stage))?;
        test_hold("MDM_TEST_UPDATE_PREPARE_HOLD", sh);
        no_return(sh, Phase::Replacing).inspect_err(|_| drop_stage(&stage))?;
        let swapped = cut::swap(&new, dir, &[], &here.exe_name);
        drop_stage(&stage);
        swapped.map_err(|e| Failure::from_tools(&e))?;
        tools::remove_former(dir);
    } else {
        let base = folder().ok_or_else(|| Failure::Other("no data folder".into()))?;
        room(&base, need)?;
        let stage = base.join("unpacked");
        let _ = std::fs::remove_dir_all(&stage);
        std::fs::create_dir_all(&stage).map_err(|e| io_failure(&e, e.to_string()))?;
        untar(file, &stage, sh)?;
        let new = has_program(tools::single_folder(&stage), &here.exe_name)?;
        elevated(
            sh,
            &Elevated::Folder {
                new: &new,
                target: dir,
                keep_extra: true,
            },
        )?;
    }
    Ok(restart(&here.exe))
}

/// The AppImage: copied beside itself, made runnable, renamed over it (one step); in a folder
/// this user can't change, by the administrator.
pub(super) fn app_image(file: &Path, sh: &Shared) -> Result<Next, Failure> {
    let target = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .ok_or_else(|| Failure::Other("not running as an AppImage".into()))?;
    let parent = target.parent().unwrap_or(Path::new("/")).to_owned();
    if tools::writable(&parent) {
        room(&parent, size_of(file))?;
        let staged = sibling(&target);
        let copied = std::fs::copy(file, &staged)
            .map_err(|e| io_failure(&e, e.to_string()))
            .and_then(|_| executable(&staged));
        copied.inspect_err(|_| {
            let _ = std::fs::remove_file(&staged);
        })?;
        if let Err(f) = no_return(sh, Phase::Replacing) {
            let _ = std::fs::remove_file(&staged);
            return Err(f);
        }
        // Its bytes on the disk before its name: a power cut leaves the old one or the new one.
        cut::flush(&staged);
        tools::retry_io(|| std::fs::rename(&staged, &target), tools::RETRY).map_err(|e| {
            let _ = std::fs::remove_file(&staged);
            io_failure(&e, e.to_string())
        })?;
    } else {
        elevated(
            sh,
            &Elevated::File {
                new: file,
                target: &target,
            },
        )?;
    }
    Ok(restart(&target))
}

/// Installing a package needs the administrator: the desktop's own password prompt (polkit's
/// pkexec) asks, the package tool installs it with what it needs, and the new copy starts. The
/// prompt closed: nothing is installed, and the window says so. Without pkexec, a prompt that
/// can't show (no polkit agent), or a package tool that failed, the package opens in the
/// system's installer from Downloads: Ubuntu's App Center (a snap) can't read DDM's hidden data
/// folder, so opened from there it showed and installed nothing.
pub(super) fn package(
    install: Install,
    file: &Path,
    here: &Here,
    sh: &Shared,
) -> Result<Next, Failure> {
    if let Some(pkexec) = on_path("pkexec")
        && let Some(argv) = package_command(install, file, &|tool| on_path(tool))
    {
        if !sh.enter(Phase::Authorizing) {
            return Err(Failure::Cancelled);
        }
        let mut cmd = Command::new(pkexec);
        cmd.args(&argv);
        match run_bounded(&mut cmd, ADMIN_LIMIT, &|| false) {
            Ran::Exited(Some(0), _) => return Ok(restart(&here.exe)),
            Ran::Exited(code, err) => match admin_outcome(false, code, &err) {
                Admin::Declined => return Err(Failure::Declined),
                other => tracing::warn!(
                    "update: the package tool didn't install {} ({other:?}, {code:?}: {})",
                    file.display(),
                    err.trim()
                ),
            },
            Ran::TimedOut => return Err(Failure::TooSlow),
            other => tracing::warn!("update: pkexec: {other:?}"),
        }
    }
    let shown = dirs::download_dir()
        .and_then(|d| {
            let to = d.join(file.file_name()?);
            std::fs::copy(file, &to).ok().map(|_| to)
        })
        .unwrap_or_else(|| file.to_owned());
    crate::launch::open_now(&shown).map_err(|e| Failure::ToolFailed(e.to_string()))?;
    Ok(Next::Opened)
}

/// The command that installs the package `file` over this copy, run as the administrator
/// (under pkexec): apt-get (the package's dependencies with it; waiting a minute for another
/// package tool to finish) else dpkg for a .deb; dnf, else zypper, else rpm for a .rpm. Each
/// given by its full path (`has`: where a tool is). None for another kind of copy, or with none
/// of the tools.
fn package_command(
    install: Install,
    file: &Path,
    has: &dyn Fn(&str) -> Option<PathBuf>,
) -> Option<Vec<OsString>> {
    let tools: &[(&str, &[&str])] = match install {
        Install::Deb => &[
            (
                "apt-get",
                &["install", "-y", "-o", "DPkg::Lock::Timeout=60"],
            ),
            ("dpkg", &["-i"]),
        ],
        Install::Rpm => &[
            ("dnf", &["install", "-y"]),
            (
                "zypper",
                &["--non-interactive", "install", "--allow-unsigned-rpm"],
            ),
            ("rpm", &["-U", "--replacepkgs"]),
        ],
        _ => return None,
    };
    let (path, args) = tools
        .iter()
        .find_map(|(tool, args)| has(tool).map(|p| (p, args)))?;
    let mut argv = vec![path.into_os_string()];
    argv.extend(args.iter().map(Into::into));
    // apt-get reads an argument with a slash as a file to install, not a package name.
    argv.push(std::path::absolute(file).ok()?.into_os_string());
    Some(argv)
}

/// `file`'s name beside it for its new copy, hidden: `.<name>.ddm-update-new`.
fn sibling(file: &Path) -> PathBuf {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    file.with_file_name(format!(".{name}.ddm-update-new"))
}

/// Make `file` runnable (rwxr-xr-x).
fn executable(file: &Path) -> Result<(), Failure> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| io_failure(&e, e.to_string()))?;
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}

/// `tar -xzf file -C out`, bounded, stopped by Cancel.
fn untar(file: &Path, out: &Path, sh: &Shared) -> Result<(), Failure> {
    let mut cmd = Command::new("tar");
    cmd.arg("-xzf").arg(file).arg("-C").arg(out);
    match run_bounded(&mut cmd, TOOL_LIMIT, &|| sh.stopped()) {
        Ran::Exited(Some(0), _) => Ok(()),
        Ran::Stopped => Err(Failure::Cancelled),
        Ran::TimedOut => Err(Failure::TooSlow),
        Ran::Exited(_, err) => Err(Failure::ToolFailed(format!("tar: {}", err.trim()))),
        Ran::Failed(e) => Err(Failure::ToolFailed(format!("tar: {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A .deb or .rpm copy's update is installed by the system's package tool, by its full path,
    /// the file given whole (apt-get takes a path with a slash as a file).
    #[test]
    fn a_package_is_installed_by_the_systems_own_tool() {
        let deb = Path::new("/home/u/.local/share/dannexdownloadmanager/updates/d.deb");
        let rpm = Path::new("/home/u/.local/share/dannexdownloadmanager/updates/d.rpm");
        let only = |tools: &'static [&'static str]| {
            move |t: &str| {
                tools
                    .contains(&t)
                    .then(|| PathBuf::from(format!("/usr/bin/{t}")))
            }
        };
        let argv = |a: Option<Vec<OsString>>| {
            a.map(|v| {
                v.iter()
                    .map(|s| s.to_string_lossy().replace('\\', "/"))
                    .collect::<Vec<_>>()
            })
        };
        let file = |p: &Path| {
            std::path::absolute(p)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        };
        assert_eq!(
            argv(package_command(
                Install::Deb,
                deb,
                &only(&["apt-get", "dpkg"])
            )),
            Some(vec![
                "/usr/bin/apt-get".into(),
                "install".into(),
                "-y".into(),
                "-o".into(),
                "DPkg::Lock::Timeout=60".into(),
                file(deb)
            ])
        );
        assert_eq!(
            argv(package_command(Install::Deb, deb, &only(&["dpkg"]))),
            Some(vec!["/usr/bin/dpkg".into(), "-i".into(), file(deb)])
        );
        assert_eq!(
            argv(package_command(Install::Rpm, rpm, &only(&["dnf", "rpm"])))
                .map(|v| v[..3].to_vec()),
            Some(vec!["/usr/bin/dnf".into(), "install".into(), "-y".into()])
        );
        assert_eq!(
            argv(package_command(
                Install::Rpm,
                rpm,
                &only(&["zypper", "rpm"])
            ))
            .map(|v| v[0].clone()),
            Some("/usr/bin/zypper".into())
        );
        assert_eq!(
            argv(package_command(Install::Rpm, rpm, &only(&["rpm"]))).map(|v| v[..3].to_vec()),
            Some(vec![
                "/usr/bin/rpm".into(),
                "-U".into(),
                "--replacepkgs".into()
            ])
        );
        // No tool, or another kind of copy: nothing to run.
        assert_eq!(package_command(Install::Deb, deb, &only(&[])), None);
        assert_eq!(
            package_command(Install::AppImage, deb, &only(&["apt-get"])),
            None
        );
    }
}
