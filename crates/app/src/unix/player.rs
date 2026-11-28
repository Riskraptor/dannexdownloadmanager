//! The Dannex Player (crate::app::player): its JSON IPC socket, and on Linux the system's mpv
//! installed through the package manager.

use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The player's JSON IPC socket (`--input-ipc-server=<path>`), connected. Fails while the player
/// hasn't made it yet (the caller tries again).
pub async fn player_socket(path: &str) -> std::io::Result<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(path).await
}

/// `name`'s full path when a folder of PATH has it.
fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Linux: the command that installs the system's package `name` (the player's) with what it needs,
/// run as the administrator under polkit's pkexec (the desktop's own password prompt): apt-get,
/// dnf, zypper or pacman, the first there, each by its full path (`has`: where a tool is). None
/// without pkexec or any of them.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn package_install_command(
    name: &str,
    has: &dyn Fn(&str) -> Option<PathBuf>,
) -> Option<Vec<std::ffi::OsString>> {
    let pkexec = has("pkexec")?;
    let tools: &[(&str, &[&str])] = &[
        ("apt-get", &["install", "-y"]),
        ("dnf", &["install", "-y"]),
        ("zypper", &["--non-interactive", "install"]),
        ("pacman", &["-S", "--noconfirm", "--needed"]),
    ];
    let (tool, args) = tools
        .iter()
        .find_map(|(tool, args)| has(tool).map(|p| (p, args)))?;
    let mut argv = vec![pkexec.into_os_string(), tool.into_os_string()];
    argv.extend(args.iter().map(Into::into));
    argv.push(name.into());
    Some(argv)
}

/// Why the player's package wasn't installed.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
pub enum PackageError {
    /// No pkexec, or no package tool DDM knows: the person installs it themselves.
    NoTool,
    /// The tool ran and failed, or the password prompt was cancelled.
    Failed,
}

/// Linux: install the system's package `name` through the package manager, the desktop asking for
/// the administrator's password ([`package_install_command`]). Waits for it (minutes, perhaps):
/// for a thread other than the window's.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn install_package(name: &str) -> Result<(), PackageError> {
    let argv = package_install_command(name, &|t| on_path(t)).ok_or(PackageError::NoTool)?;
    tracing::info!("player: installing the system's {name} package with {argv:?}");
    let ok = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        Ok(())
    } else {
        Err(PackageError::Failed)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    /// The player's package: through pkexec, with the first package tool there; none without
    /// pkexec or a tool.
    #[test]
    fn the_players_package_installs_through_the_package_manager() {
        use std::path::PathBuf;
        let with = |tools: &'static [&'static str]| {
            move |t: &str| {
                tools
                    .contains(&t)
                    .then(|| PathBuf::from(format!("/usr/bin/{t}")))
            }
        };
        let argv =
            super::package_install_command("mpv", &with(&["pkexec", "dnf", "zypper"])).unwrap();
        assert_eq!(
            argv,
            ["/usr/bin/pkexec", "/usr/bin/dnf", "install", "-y", "mpv"]
                .map(std::ffi::OsString::from)
        );
        let apt = super::package_install_command("mpv", &with(&["pkexec", "apt-get"])).unwrap();
        assert_eq!(apt[1], "/usr/bin/apt-get");
        assert!(super::package_install_command("mpv", &with(&["apt-get"])).is_none());
        assert!(super::package_install_command("mpv", &with(&["pkexec"])).is_none());
    }
}
