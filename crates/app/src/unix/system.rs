//! What the system says of itself: its name and version, a screen reader listening, the
//! wheel's rows a notch.

use std::process::Command;

/// The system and its version, for problem reports: "macOS 15.1" (sw_vers), or the Linux
/// distribution's name from /etc/os-release ("Ubuntu 24.04.1 LTS").
pub fn os_version() -> String {
    if cfg!(target_os = "macos") {
        let v = crate::launch::output_within(
            Command::new("sw_vers").arg("-productVersion"),
            std::time::Duration::from_secs(2),
        )
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
        return format!("macOS {v}").trim_end().to_owned();
    }
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim_matches('"').to_owned())
        })
        .unwrap_or_else(|| "Linux".into())
}

/// `win32::assistive_technology_listening`: Linux's AT-SPI adapter answers a screen reader with
/// the first tree a frame produces (no placeholder to replace), and macOS has no such cheap
/// question; there, as on Windows, a window's tree is ready at once for any window read after
/// the first one (egui keeps AccessKit on from the first request).
pub fn assistive_technology_listening() -> bool {
    false
}

/// `win32::wheel_lines`: Linux and macOS have no such setting shared by every toolkit; three
/// rows a notch, as GTK, Qt and Windows' default do.
pub fn wheel_lines() -> Option<f32> {
    Some(3.0)
}

/// This computer's graphics drivers, in words that change with them (renderer/failure.rs): on
/// Linux NVIDIA's own version and the times of the installed Vulkan drivers' files (Mesa's come
/// with its OpenGL), on macOS the system's version, as its drivers are part of it.
pub fn graphics_drivers() -> String {
    if cfg!(target_os = "macos") {
        return os_version();
    }
    let mut found: Vec<String> = std::fs::read_to_string("/proc/driver/nvidia/version")
        .ok()
        .and_then(|t| t.lines().next().map(|l| l.trim().to_owned()))
        .into_iter()
        .collect();
    for folder in [
        "/usr/share/vulkan/icd.d",
        "/usr/local/share/vulkan/icd.d",
        "/etc/vulkan/icd.d",
    ] {
        for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let time = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            found.push(format!("{} {time}", e.file_name().to_string_lossy()));
        }
    }
    found.sort();
    found.join(", ")
}

/// The whole computer's processor time so far, (idle, total), in clock ticks: Linux's
/// /proc/stat (idle and I/O wait as idle). macOS has no such file here: None, and the
/// renderer's first-frame watch then goes by its time alone.
pub fn cpu_times() -> Option<(u64, u64)> {
    let stat = std::fs::read_to_string("/proc/stat").ok()?;
    let line = stat.lines().find(|l| l.starts_with("cpu "))?;
    let n: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse().ok())
        .collect();
    if n.len() < 5 {
        return None;
    }
    let idle = n[3] + n[4];
    Some((idle, n.iter().sum()))
}

/// The address of a page of the system's settings (`crate::launch::open_system_page`). Linux:
/// none, as every desktop has settings of its own and no common way to them. macOS: none for
/// its firewall, which has no rules for what goes out.
pub fn system_page(page: crate::network::SystemPage) -> Option<std::ffi::OsString> {
    use crate::network::SystemPage;
    if !cfg!(target_os = "macos") {
        return None;
    }
    let name = match page {
        SystemPage::Network => "network",
        SystemPage::Clock => "datetime",
        SystemPage::Firewall => return None,
    };
    Some(format!("x-apple.systempreferences:com.apple.preference.{name}").into())
}
