//! The browsers: the default one and its version (#668), and those installed, for the browser
//! extension's offer.

use std::path::{Path, PathBuf};
use std::process::Command;

/// What `cmd` prints, trimmed, when it succeeds within `secs` seconds (`launch::output_within`).
fn printed_within(cmd: &mut Command, secs: u64) -> Option<String> {
    crate::launch::output_within(cmd, std::time::Duration::from_secs(secs))
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// The default browser (#668): the desktop's choice for web links (`xdg-settings`, else
/// `mimeapps.list`), the program its `.desktop` file runs, and that program's version (Firefox's
/// `application.ini` beside it, else its `--version`, on this thread, bounded in time). None when
/// it isn't a browser DDM knows (DDM then speaks as Chrome).
#[cfg(target_os = "linux")]
pub fn default_browser() -> Option<mdm_engine::agent::Found> {
    use crate::defaultbrowser::{exec_program, mimeapps_https, version_in};
    use crate::xdgicons::{Dirs, ini_value};
    use mdm_engine::agent::{Browser, Found};
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let home = var("HOME");
    let desktop = printed_within(
        Command::new("xdg-settings").args(["get", "default-web-browser"]),
        5,
    )
    .filter(|d| d.ends_with(".desktop"))
    .or_else(|| {
        let config =
            var("XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|h| format!("{h}/.config")));
        let lists = config
            .iter()
            .map(|c| format!("{c}/mimeapps.list"))
            .chain(["/etc/xdg/mimeapps.list".to_owned()]);
        lists
            .filter_map(|l| std::fs::read_to_string(l).ok())
            .find_map(|t| mimeapps_https(&t))
    })?;
    let dirs = Dirs::new(
        home.as_deref(),
        var("XDG_DATA_HOME").as_deref(),
        var("XDG_DATA_DIRS").as_deref(),
    );
    // Snaps' and Flatpaks' launchers, also when the session's XDG_DATA_DIRS doesn't list them.
    let entry = dirs
        .data
        .iter()
        .map(|d| d.join("applications"))
        .chain(
            [
                "/var/lib/snapd/desktop/applications",
                "/var/lib/flatpak/exports/share/applications",
            ]
            .map(PathBuf::from),
        )
        .find_map(|d| std::fs::read_to_string(d.join(&desktop)).ok());
    let program = entry
        .as_deref()
        .and_then(|e| ini_value(e, "Desktop Entry", "Exec"))
        .and_then(|e| exec_program(&e));
    let base = program
        .as_deref()
        .and_then(|p| Path::new(p).file_name())
        .map(|b| b.to_string_lossy().into_owned());
    let browser = Browser::named(&desktop).or_else(|| base.as_deref().and_then(Browser::named))?;
    let firefox = matches!(browser, Browser::Firefox | Browser::FirefoxFork);
    // A Flatpak's launcher would start its sandbox, and its files are inside it: its version
    // stays unknown (DDM's estimate of today's).
    let program = program.filter(|_| base.as_deref() != Some("flatpak"));
    let install = program
        .as_deref()
        .filter(|_| firefox)
        .and_then(|p| firefox_install(p, browser == Browser::Firefox));
    let version = install
        .as_ref()
        .and_then(|d| std::fs::read_to_string(d.join("application.ini")).ok())
        .and_then(|t| ini_value(&t, "App", "Version"))
        .or_else(|| {
            let program = program.as_deref()?;
            version_in(&printed_within(Command::new(program).arg("--version"), 10)?)
        });
    // Ubuntu's own Firefox (its snap) says so in its User-Agent, and its distribution file
    // names Ubuntu as its partner.
    let ubuntu = install
        .and_then(|d| std::fs::read_to_string(d.join("distribution/distribution.ini")).ok())
        .is_some_and(|t| t.contains("partner.id=\"ubuntu\""));
    Some(Found {
        browser,
        version,
        ubuntu,
    })
}

/// The folder a Firefox `program` runs from (the one holding its `application.ini`): a snap's
/// (`/snap/bin/firefox` → `/snap/firefox/current/usr/lib/firefox`), the program's own folder
/// with its links followed, else (`plain`: Firefox itself, not a fork) the distributions' usual
/// places, for a `/usr/bin/firefox` that is a script.
#[cfg(target_os = "linux")]
fn firefox_install(program: &str, plain: bool) -> Option<PathBuf> {
    let path = if program.contains('/') {
        PathBuf::from(program)
    } else {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|d| d.join(program))
            .find(|p| p.is_file())?
    };
    let snap = path
        .strip_prefix("/snap/bin")
        .ok()
        .and_then(|n| n.to_str())
        .map(|n| PathBuf::from(format!("/snap/{n}/current/usr/lib/{n}")));
    let own = std::fs::canonicalize(&path)
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let usual = ["/usr/lib/firefox", "/usr/lib64/firefox", "/opt/firefox"]
        .map(PathBuf::from)
        .into_iter()
        .filter(|_| plain);
    snap.into_iter()
        .chain(own)
        .chain(usual)
        .find(|d| d.join("application.ini").is_file())
}

/// The default browser (#668): the app macOS opens https links with (LaunchServices' handlers;
/// none set is Safari), and its version (its Info.plist's). None when it isn't a browser DDM
/// knows (DDM then speaks as Chrome).
#[cfg(target_os = "macos")]
pub fn default_browser() -> Option<mdm_engine::agent::Found> {
    use mdm_engine::agent::{Browser, Found};
    let handlers = printed_within(
        Command::new("defaults").args([
            "read",
            "com.apple.LaunchServices/com.apple.launchservices.secure",
            "LSHandlers",
        ]),
        5,
    );
    let id = handlers
        .as_deref()
        .and_then(|h| crate::defaultbrowser::ls_handler(h, "https"))
        .unwrap_or_else(|| "com.apple.safari".to_owned());
    let browser = Browser::named(&id)?;
    // Where the app is: Spotlight's answer, else where browsers install themselves.
    let safe_id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let found = printed_within(
        Command::new("mdfind").arg(format!("kMDItemCFBundleIdentifier == '{safe_id}'c")),
        5,
    )
    .and_then(|o| o.lines().find(|l| l.ends_with(".app")).map(PathBuf::from));
    let app = found.or_else(|| {
        let name = match browser {
            Browser::Chrome => "Google Chrome",
            Browser::Edge => "Microsoft Edge",
            Browser::Brave => "Brave Browser",
            other => other.name(),
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        [
            Some(PathBuf::from("/Applications")),
            home.map(|h| h.join("Applications")),
        ]
        .into_iter()
        .flatten()
        .map(|d| d.join(format!("{name}.app")))
        .find(|a| a.is_dir())
    });
    let version = app.and_then(|a| {
        printed_within(
            Command::new("defaults")
                .arg("read")
                .arg(a.join("Contents/Info"))
                .arg("CFBundleShortVersionString"),
            5,
        )
    });
    Some(Found {
        browser,
        version,
        ubuntu: false,
    })
}

/// The browsers installed, by name, with their program: the app bundle on macOS (in
/// /Applications or ~/Applications), the command on the PATH on Linux. The browser extension's
/// offer (extension.rs) opens its page in each.
pub fn browsers() -> Vec<(String, PathBuf)> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let found = |names: &[&str], dirs: &[PathBuf]| {
        names
            .iter()
            .flat_map(|n| dirs.iter().map(move |d| d.join(n)))
            .find(|p| p.exists())
    };
    let mac = cfg!(target_os = "macos");
    let dirs: Vec<PathBuf> = if mac {
        vec![PathBuf::from("/Applications"), home.join("Applications")]
    } else {
        std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default()
    };
    // A Flatpak browser (`app.zen_browser.zen` …) isn't listed: its sandbox can't start the
    // native host, so the extension couldn't reach DDM (docs/browser-help.md). Nor is a Chromium
    // browser that runs as a Snap (Ubuntu's Chromium): it starts the host inside its sandbox,
    // which can't read DDM's data folder (~/.local/share is hidden from Snaps) and so started a
    // second, sandboxed DDM. The Snap Firefox is listed: it starts the host through the desktop
    // portal, outside its sandbox.
    mdm_ipc::browsers::BROWSERS
        .iter()
        .filter_map(|b| {
            let names = if mac { b.mac_apps } else { b.linux_cmds };
            found(names, &dirs).map(|p| (b, p))
        })
        .filter(|(b, p)| mac || b.family == mdm_ipc::browsers::Family::Gecko || !is_snap(p))
        .map(|(b, p)| (b.name.to_owned(), p))
        .collect()
}

/// Linux: whether the command `p` starts a Snap: /snap/bin's links to `snap`, or the short
/// scripts some distributions put in /usr/bin to start the Snap in a package's place.
fn is_snap(p: &Path) -> bool {
    if std::fs::canonicalize(p).is_ok_and(|real| real.ends_with("usr/bin/snap")) {
        return true;
    }
    std::fs::metadata(p).is_ok_and(|m| m.len() < 16 * 1024)
        && std::fs::read(p)
            .is_ok_and(|b| b.starts_with(b"#!") && b.windows(10).any(|w| w == b"/snap/bin/"))
}
