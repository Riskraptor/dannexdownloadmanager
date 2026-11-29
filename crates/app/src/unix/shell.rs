//! Files and programs through the desktop: sounds, a file shown in its folder, Open with, the
//! torrent link handler, and a page opened in a chosen browser.

use std::path::Path;
use std::process::{Command, Stdio};

/// Run a tool quietly, without waiting for it.
fn spawn(cmd: &mut Command) {
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Options → Sounds: play a sound file (macOS: afplay; Linux: PulseAudio / PipeWire's paplay,
/// else ALSA's aplay).
pub fn play_sound(file: &str) {
    if cfg!(target_os = "macos") {
        spawn(Command::new("afplay").arg(file));
    } else {
        let file = file.to_owned();
        std::thread::spawn(move || {
            let played = Command::new("paplay")
                .arg(&file)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !played {
                spawn(Command::new("aplay").arg("-q").arg(&file));
            }
        });
    }
}

/// How long the file manager has to answer ShowItems before its folder is opened instead: one
/// started for it (D-Bus activation) answers in a second or two.
const SHOW_ITEMS_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Show the file selected in the file manager (macOS: Finder; Linux: the desktop's file
/// manager through D-Bus, else its folder opened). Returns at once: the file manager is asked
/// on a thread of its own (crate::launch), as one slow to start, or that never answers, froze
/// the window for as long as `gdbus` waited (#222); when it doesn't answer within
/// [`SHOW_ITEMS_LIMIT`], the folder is opened instead.
///
/// `gdbus` rather than a zbus call: the same tool and call the desktops answered before, ended
/// at the limit by crate::launch (zbus's blocking calls have no time limit of their own, and a
/// connection to the session bus would be made for this one call).
pub fn show_in_folder(path: &Path) {
    let dir = path.parent().map(Path::to_path_buf);
    if !path.exists() {
        if let Some(dir) = dir.filter(|d| d.is_dir()) {
            crate::launch::open(dir);
        }
        return;
    }
    if cfg!(target_os = "macos") {
        spawn(Command::new("open").arg("-R").arg(path));
        return;
    }
    let Ok(url) = url::Url::from_file_path(path) else {
        return;
    };
    let mut gdbus = Command::new("gdbus");
    gdbus.args([
        "call",
        "--session",
        "--dest",
        "org.freedesktop.FileManager1",
        "--object-path",
        "/org/freedesktop/FileManager1",
        "--method",
        "org.freedesktop.FileManager1.ShowItems",
        &format!("['{}']", url.as_str().replace('\'', "%27")),
        "",
    ]);
    crate::launch::run_detached_with_fallback(gdbus, SHOW_ITEMS_LIMIT, move || {
        if let Some(dir) = dir {
            let _ = open::that_detached(dir);
        }
    });
}

/// `win32::open_with`: the system's chooser of apps for `path`, which opens it with the one
/// picked. Waits for it, so for a thread other than the window's (dialogs::open_with).
///
/// macOS: AppleScript's `choose application` (the system's list of applications, in its own
/// language), then `open -a` with the one picked; cancelled, nothing happens. Linux: the desktop
/// portal's OpenURI.OpenFile with `ask` (GNOME, KDE and the others show their "Open With"
/// chooser); with no portal to answer, the file opens with its default app, as Open does, and the
/// log says why. `Err` only when that fails too.
pub fn open_with(path: &Path) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        let picked = Command::new("osascript")
            .args(["-e", "POSIX path of (choose application as alias)"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        // Cancel ends the script with an error (-128): nothing to open.
        let app = String::from_utf8_lossy(&picked.stdout).trim().to_owned();
        if picked.status.success() && !app.is_empty() {
            spawn(Command::new("open").arg("-a").arg(app).arg(path));
        }
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    match portal_open_with(path) {
        Ok(()) => return Ok(()),
        Err(e) => tracing::info!("open with: no desktop portal's chooser ({e}): the default app"),
    }
    open::that_detached(path).map_err(|e| e.to_string())
}

/// The desktop portal's chooser for `path` (OpenURI.OpenFile, the file handed over open, `ask`
/// set): the portal answers at once with its request and shows the chooser itself.
#[cfg(target_os = "linux")]
fn portal_open_with(path: &Path) -> Result<(), String> {
    use std::os::fd::AsFd;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let conn = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    let mut options = std::collections::HashMap::new();
    options.insert("ask", zbus::zvariant::Value::from(true));
    conn.call_method(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.portal.OpenURI"),
        "OpenFile",
        &("", zbus::zvariant::Fd::from(file.as_fd()), options),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Options → Downloads → open magnet links and .torrent files with Dannex Download Manager:
/// Linux records it with xdg-mime for the desktop entry the packages install (turning it off
/// leaves the choice to the desktop's settings). Not on macOS yet: it hands links to an app as
/// open-URL events, which the app doesn't receive.
pub fn set_torrent_handlers(on: bool) {
    // An off-screen copy is a test's (crate::offscreen): the user's choice is never its to change.
    if crate::offscreen() {
        tracing::info!("torrent associations {on}: off-screen, not written");
        return;
    }
    if on && !cfg!(target_os = "macos") {
        spawn(Command::new("xdg-mime").args([
            "default",
            "dannexdownloadmanager.desktop",
            "x-scheme-handler/magnet",
            "application/x-bittorrent",
        ]));
    }
}

/// The types the Dannex Player opens (`mdm_ipc::PLAYER_EXTS`'s, as Linux names them).
pub const PLAYER_MIME: [&str; 21] = [
    "video/mp4",
    "video/x-m4v",
    "video/x-matroska",
    "video/webm",
    "video/x-msvideo",
    "video/quicktime",
    "video/x-ms-wmv",
    "video/x-flv",
    "video/mpeg",
    "video/mp2t",
    "video/3gpp",
    "video/ogg",
    "audio/mpeg",
    "audio/mp4",
    "audio/aac",
    "audio/flac",
    "audio/ogg",
    "audio/opus",
    "audio/x-wav",
    "audio/x-ms-wma",
    "audio/x-matroska",
];

/// The desktop entry that opens files in the Dannex Player (`/play`), the packages' own or, for
/// the AppImage and the tar.gz, one written in the home folder for the program run now.
pub fn player_desktop_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Dannex Player\nComment=Video and music player\n\
         Exec=\"{}\" /play %F\nIcon=dannexdownloadmanager\nTerminal=false\nNoDisplay=false\n\
         Categories=AudioVideo;Player;Video;Audio;\nMimeType={};\n",
        exe.display(),
        PLAYER_MIME.join(";")
    )
}

/// Makes the Dannex Player what opens videos and music (Linux: its desktop entry, then
/// `xdg-mime default` for its types). macOS: the Finder hands files to an app through Apple
/// events, which DDM's window library doesn't pass on yet, so it isn't offered there (false).
pub fn offer_player() -> bool {
    if crate::offscreen() || cfg!(target_os = "macos") {
        return false;
    }
    let packaged = Path::new("/usr/share/applications/dannex-player.desktop").is_file();
    if !packaged {
        let (Some(home), Ok(exe)) = (std::env::var_os("HOME"), std::env::current_exe()) else {
            return false;
        };
        let dir = Path::new(&home).join(".local/share/applications");
        if std::fs::create_dir_all(&dir).is_err()
            || std::fs::write(
                dir.join("dannex-player.desktop"),
                player_desktop_entry(&exe),
            )
            .is_err()
        {
            return false;
        }
        spawn(Command::new("update-desktop-database").arg(&dir));
    }
    spawn(
        Command::new("xdg-mime")
            .arg("default")
            .arg("dannex-player.desktop")
            .args(PLAYER_MIME),
    );
    true
}

/// Open `url` in the browser whose program is `program` (from `browsers`).
pub fn open_in(program: &Path, url: &str) {
    if cfg!(target_os = "macos") {
        spawn(Command::new("open").arg("-a").arg(program).arg(url));
    } else {
        spawn(Command::new(program).arg(url));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod player_entry_tests {
    /// The home folder's desktop entry opens files in the player (`/play`) for every type, as
    /// the packages' does (tools/installer/build-linux.sh).
    #[test]
    fn the_desktop_entry_plays_every_type() {
        let e = super::player_desktop_entry(std::path::Path::new("/opt/DDM/dannexdownloadmanager"));
        assert!(
            e.contains("Exec=\"/opt/DDM/dannexdownloadmanager\" /play %F"),
            "{e}"
        );
        let script = include_str!("../../../../tools/installer/build-linux.sh");
        for mime in super::PLAYER_MIME {
            assert!(e.contains(mime), "{mime}");
            assert!(script.contains(mime), "the packages' entry lacks {mime}");
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    /// The child of [`show_in_folder_never_waits_for_the_file_manager`]: the file it shows.
    const SHOW_CHILD: &str = "MDM_TEST_SHOW_IN_FOLDER_CHILD";

    /// #222: a file manager that never answers ShowItems (here a `gdbus` that hangs for 30 s)
    /// leaves `show_in_folder` returning at once, and the folder is opened instead after
    /// SHOW_ITEMS_LIMIT (here an `xdg-open` that notes what it was given). PATH is the test's
    /// own, so the test runs itself again as a child with it (no `set_var` in a test).
    #[test]
    fn show_in_folder_never_waits_for_the_file_manager() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::{Duration, Instant};
        if let Some(file) = std::env::var_os(SHOW_CHILD) {
            let file = std::path::PathBuf::from(file);
            let start = Instant::now();
            super::show_in_folder(&file);
            println!(
                "show_in_folder returned after {} ms",
                start.elapsed().as_millis()
            );
            // The fallback runs on its thread: wait for it before the child ends.
            let opened = file.with_file_name("opened.txt");
            let until = Instant::now() + Duration::from_secs(15);
            while !opened.exists() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
            }
            return;
        }
        let root = std::env::temp_dir().join(format!("mdm-show-222-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (bin, folder) = (root.join("bin"), root.join("Downloads"));
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("done.zip");
        std::fs::write(&file, b"test").unwrap();
        let opened = folder.join("opened.txt");
        let tool = |name: &str, body: String| {
            let p = bin.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        tool("gdbus", "exec sleep 30".into());
        tool("xdg-open", format!("echo \"$1\" > '{}'", opened.display()));
        // Only these tools and the system's (no Windows programs under WSL, no real opener).
        let path = format!("{}:/usr/bin:/bin", bin.display());
        let start = Instant::now();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "unix::shell::tests::show_in_folder_never_waits_for_the_file_manager",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(SHOW_CHILD, &file)
            .env("PATH", path)
            .output()
            .unwrap();
        let took = start.elapsed();
        let text = String::from_utf8_lossy(&out.stdout);
        // libtest prints the test's name on the same line, before it.
        let returned = text
            .split("show_in_folder returned after ")
            .nth(1)
            .and_then(|l| l.split(" ms").next()?.parse::<u64>().ok())
            .unwrap_or_else(|| panic!("the child said nothing: {text}"));
        assert!(
            returned < 500,
            "show_in_folder waited {returned} ms for gdbus"
        );
        let shown = std::fs::read_to_string(&opened).unwrap_or_default();
        assert_eq!(
            shown.trim(),
            folder.display().to_string(),
            "the folder wasn't opened"
        );
        // The folder opened after the limit, not after gdbus's 30 s.
        assert!(took < Duration::from_secs(20), "took {took:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
