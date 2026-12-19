//! Starting with the session: an XDG autostart entry on Linux, a LaunchAgent on macOS, kept up
//! to date with the program and its `/startup` (#226).

use std::path::{Path, PathBuf};

use super::program;

/// Where "start with the session" is kept: an XDG autostart entry on Linux, a LaunchAgent on
/// macOS.
fn startup_file() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    if cfg!(target_os = "macos") {
        Some(home.join("Library/LaunchAgents/io.github.riskraptor.dannexdownloadmanager.plist"))
    } else {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        Some(config.join("autostart/dannexdownloadmanager.desktop"))
    }
}

pub fn run_at_startup() -> bool {
    startup_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .is_some_and(|text| entry_starts(&text, cfg!(target_os = "macos"), Path::is_file))
}

/// Whether a startup entry starts something: the program it names is there (an AppImage moved or
/// deleted since leaves an entry that leads nowhere), and the desktop's own list of such programs
/// hasn't turned it off (`Hidden`, GNOME's `X-GNOME-Autostart-enabled`).
fn entry_starts(text: &str, macos: bool, there: impl Fn(&Path) -> bool) -> bool {
    let off = !macos
        && text.lines().any(|l| {
            let l: String = l.split_whitespace().collect();
            l.eq_ignore_ascii_case("Hidden=true")
                || l.eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false")
        });
    !off && entry_program(text, macos).is_some_and(|p| there(Path::new(&p)))
}

/// The startup entry for the program `exe`: started with the session, DDM waits in the
/// notification area (`/startup`, #226). A LaunchAgent on macOS, an XDG autostart entry on
/// Linux.
fn startup_entry(exe: &Path, macos: bool) -> String {
    let exe = exe.display().to_string();
    let arg = mdm_ipc::STARTUP;
    if macos {
        let exe = exe
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n\
             \x20 <key>Label</key><string>io.github.riskraptor.dannexdownloadmanager</string>\n\
             \x20 <key>ProgramArguments</key><array><string>{exe}</string>\
             <string>{arg}</string></array>\n\
             \x20 <key>RunAtLoad</key><true/>\n\
             </dict>\n</plist>\n"
        )
    } else {
        // Desktop Entry quoting: the path in double quotes, with \ " ` $ escaped.
        let quoted: String = exe
            .chars()
            .flat_map(|c| match c {
                '\\' | '"' | '`' | '$' => vec!['\\', c],
                c => vec![c],
            })
            .collect();
        format!(
            "[Desktop Entry]\nType=Application\nName=Dannex Download Manager\n\
             Exec=\"{quoted}\" {arg}\nIcon=dannexdownloadmanager\nTerminal=false\n\
             X-GNOME-Autostart-enabled=true\n"
        )
    }
}

/// A startup entry written before #226 for the program `exe`: it names that program but passes
/// no `/startup`. Another copy's entry (an AppImage elsewhere) is not this one's to rewrite.
fn startup_outdated(text: &str, exe: &Path, macos: bool) -> bool {
    !text.contains(mdm_ipc::STARTUP)
        && entry_program(text, macos).is_some_and(|p| Path::new(&p) == exe)
}

/// The program a startup entry starts: a LaunchAgent's first argument, an autostart entry's
/// `Exec=` program (unquoted as the Desktop Entry specification quotes it).
fn entry_program(text: &str, macos: bool) -> Option<String> {
    if macos {
        let start = text.find("<array><string>")? + "<array><string>".len();
        let end = start + text[start..].find("</string>")?;
        return Some(
            text[start..end]
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&"),
        );
    }
    let line = text.lines().find_map(|l| l.strip_prefix("Exec="))?;
    let Some(rest) = line.strip_prefix('"') else {
        return line.split_whitespace().next().map(str::to_owned);
    };
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '"' => return Some(out),
            c => out.push(c),
        }
    }
    None
}

pub fn set_run_at_startup(on: bool) {
    let (Some(file), Some(exe)) = (startup_file(), program()) else {
        return;
    };
    if !on {
        let _ = std::fs::remove_file(&file);
        return;
    }
    let text = startup_entry(&exe, cfg!(target_os = "macos"));
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&file, text);
}

/// The startup entry written again with its argument when it was written without (by versions
/// before 0.5.0) for this very program (#226).
pub fn update_run_at_startup() {
    let (Some(file), Some(exe)) = (startup_file(), program()) else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&file) else {
        return;
    };
    if startup_outdated(&text, &exe, cfg!(target_os = "macos")) {
        tracing::info!("startup entry written again, to start in the notification area");
        set_run_at_startup(true);
    }
}

#[cfg(test)]
mod startup_tests {
    use super::{entry_program, entry_starts, startup_entry, startup_outdated};
    use std::path::Path;

    /// The entries versions before 0.5.0 wrote: the program alone.
    fn old_entry(exe: &str, macos: bool) -> String {
        if macos {
            format!(
                "<plist version=\"1.0\">\n<dict>\n  <key>ProgramArguments</key><array>\
                 <string>{exe}</string></array>\n  <key>RunAtLoad</key><true/>\n</dict>\n</plist>\n"
            )
        } else {
            format!("[Desktop Entry]\nType=Application\nExec=\"{exe}\"\nTerminal=false\n")
        }
    }

    /// The autostart entry and the LaunchAgent start DDM with `/startup` (#226), and name the
    /// program as it is, quoting and all.
    #[test]
    fn the_startup_entries_start_mdm_in_the_tray() {
        for exe in [
            "/home/ana/Apps/Dannex Download Manager.AppImage",
            "/opt/mdm/dannexdownloadmanager",
            "/Applications/Dannex Download Manager.app/Contents/MacOS/dannexdownloadmanager",
            "/home/a\"b$c/m&d<m>",
        ] {
            for macos in [false, true] {
                let text = startup_entry(Path::new(exe), macos);
                assert!(text.contains("/startup"), "{text}");
                assert_eq!(entry_program(&text, macos).as_deref(), Some(exe), "{text}");
                assert!(!startup_outdated(&text, Path::new(exe), macos));
            }
        }
        let desktop = startup_entry(Path::new("/opt/mdm/dannexdownloadmanager"), false);
        assert!(desktop.contains("Exec=\"/opt/mdm/dannexdownloadmanager\" /startup\n"));
        let plist = startup_entry(Path::new("/opt/mdm/dannexdownloadmanager"), true);
        assert!(plist.contains(
            "<array><string>/opt/mdm/dannexdownloadmanager</string><string>/startup</string></array>"
        ));
    }

    /// "Start with the system" was ticked though the program its entry names was gone.
    #[test]
    fn an_entry_that_leads_nowhere_is_off() {
        let exe = "/home/ana/Apps/Dannex Download Manager.AppImage";
        for macos in [false, true] {
            let text = startup_entry(Path::new(exe), macos);
            assert!(entry_starts(&text, macos, |p| p == Path::new(exe)));
            assert!(!entry_starts(&text, macos, |_| false));
            assert!(!entry_starts("", macos, |_| true));
        }
        // Turned off in the desktop's own settings.
        let text = startup_entry(Path::new(exe), false);
        assert!(!entry_starts(
            &format!("{text}Hidden=true\n"),
            false,
            |_| true
        ));
        let off = text.replace("enabled=true", "enabled=false");
        assert!(!entry_starts(&off, false, |_| true));
    }

    /// An entry of a version before 0.5.0 for this program is written again; another copy's is not.
    #[test]
    fn old_startup_entries_are_rewritten() {
        let exe = "/home/ana/Apps/Dannex Download Manager.AppImage";
        for macos in [false, true] {
            assert!(startup_outdated(
                &old_entry(exe, macos),
                Path::new(exe),
                macos
            ));
            assert!(!startup_outdated(
                &old_entry("/elsewhere/mdm.AppImage", macos),
                Path::new(exe),
                macos
            ));
        }
        assert!(!startup_outdated("", Path::new(exe), false));
    }
}
