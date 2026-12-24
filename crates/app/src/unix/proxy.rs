//! The system's own proxy configuration script on Linux and macOS.

use std::process::Command;

/// Its address, when the system's proxy is an automatic one: macOS's network settings through
/// `scutil`, GNOME's (and the desktops that keep to them) through `gsettings`. Runs a program:
/// beside the window.
pub fn proxy_script() -> Option<String> {
    let ask = |program: &str, args: &[&str]| {
        let mut cmd = Command::new(program);
        cmd.args(args);
        let out = crate::launch::output_within(&mut cmd, std::time::Duration::from_secs(3))?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    #[cfg(target_os = "macos")]
    return crate::pacfetch::scutil_script(&ask("/usr/sbin/scutil", &["--proxy"])?);
    #[cfg(target_os = "linux")]
    return crate::pacfetch::gsettings_script(&ask(
        "gsettings",
        &["list-recursively", "org.gnome.system.proxy"],
    )?);
}
