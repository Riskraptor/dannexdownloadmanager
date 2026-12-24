#![windows_subsystem = "windows"]

mod after;
mod app;
mod assoc;
mod autohelpers;
mod autoresume;
mod batch;
mod cantstart;
mod categories;
mod checksum;
mod chrome;
mod clipboard;
mod cliside;
mod clock;
mod columnsdlg;
mod countries;
mod crash;
mod crashui;
mod datefmt;
mod debrid;
mod defaultbrowser;
mod deferred_rename;
mod derive;
mod desk;
mod dialogs;
mod droptarget;
mod ed2k;
mod ending;
mod errors;
mod extension;
mod extractq;
mod fileicons;
mod films;
mod find;
mod firewall;
mod framestats;
mod gallerydlg;
mod grabber;
mod grabproj;
mod grabview;
mod handback;
mod headless;
mod help;
mod helpers;
mod hotkey;
mod hotkeydlg;
mod i18n;
mod icons;
mod instant;
mod lan;
mod langpick;
mod launch;
mod leftovers;
mod library;
mod linkfile;
mod list;
mod listpane;
mod lists;
mod loading;
mod logo;
mod look;
mod lowmem;
mod metalinkdlg;
mod missing;
mod model;
mod movies;
mod native;
mod netwatch;
mod network;
mod networks;
mod notes;
mod notify;
mod options;
mod ownfiles;
mod pacfetch;
mod palette;
mod phones;
mod playlistdlg;
mod postdlg;
mod progress;
mod properties;
mod queue;
mod quota;
mod refresh;
mod regional;
mod remote;
mod renderer;
mod rss;
mod rssdlg;
// Safe by default: marks, fingerprints, VirusTotal, warnings before Open (safety/).
mod safety;
mod scale;
mod scheduler;
mod schemes;
mod scrollbar;
// Torrent search: torrents found on the BitTorrent DHT, indexed and searched here (search/).
mod search;
mod secrets;
mod selection;
mod settings;
mod settingsdlg;
mod settingsfile;
mod sitegrabdlg;
mod siterest;
mod smallwin;
mod space;
mod speedgraph;
mod starttime;
mod stats;
mod statsdlg;
mod store;
mod subfind;
mod sublangs;
mod subscriptions;
mod texloader;
mod theme;
mod themefile;
mod themeicons;
mod themepick;
mod toolbar;
mod torrentdlg;
mod torrentfiles;
mod torrents;
mod transfer;
mod trash;
mod tray;
#[cfg(unix)]
mod unix;
mod update;
mod videodlg;
mod videolookup;
mod viruscheck;
mod wake;
mod whereis;
#[cfg(windows)]
mod win32;
mod winui;
#[cfg(any(target_os = "linux", test))]
mod xdgicons;
mod zippick;

/// The main window's title (dialogs find their owner by it).
pub const MAIN_TITLE: &str = concat!("Dannex Download Manager ", env!("CARGO_PKG_VERSION"));

/// The app icon (art/, drawn by tools/icon/comet_logo.py; sizes by build_icon.py), for windows that
/// show one as IDM's do: the 256 px size, which the system scales down for the title bar, the
/// taskbar and Alt+Tab. On Windows each window is then given the sizes drawn for its title bar
/// and taskbar at its display's scaling instead (`win32::crisp_icons`, `logo`), which stay sharp
/// at 16 px. On macOS none: the Dock keeps the app bundle's own icon (AppIcon.icns, every size,
/// tools/installer/build-macos.sh), which an icon set at run time would replace.
pub fn app_icon() -> std::sync::Arc<egui::IconData> {
    if cfg!(target_os = "macos") {
        // eframe takes an empty icon as "none" (AppTitleIconSetter).
        static NONE: std::sync::OnceLock<std::sync::Arc<egui::IconData>> =
            std::sync::OnceLock::new();
        return NONE.get_or_init(Default::default).clone();
    }
    app_picture()
}

/// The app icon's picture, the 256 px size, on every system: what DDM draws or hands over as a
/// picture (the tray's icon, macOS's menu bar item; the crash report window's heading). Not
/// [`app_icon`], empty on macOS: an empty picture can't be made into the menu bar item, so macOS
/// had none and closing the window quit (#529).
pub fn app_picture() -> std::sync::Arc<egui::IconData> {
    static ICON: std::sync::OnceLock<std::sync::Arc<egui::IconData>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        let png = include_bytes!("../assets/icons/app/mdm-256.png");
        std::sync::Arc::new(eframe::icon_data::from_png_bytes(png).unwrap_or_default())
    })
    .clone()
}

/// MDM_OFFSCREEN=1, for screenshots and checks (tools/lab/docs-shots.ps1): every window opens
/// far off the screens, never takes the focus and has no taskbar button, and there is no tray
/// icon and no sound, so nothing shows while it runs. The windows still draw, and PrintWindow
/// captures them.
pub fn offscreen() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MDM_OFFSCREEN").is_some_and(|v| v == "1"))
}

/// The clipboard's text, if any. Never read in an off-screen run ([`offscreen`]): its windows
/// open from scripts, and the clipboard belongs to the person at the computer (Add URL's
/// address came from it, and was fetched). It may wait for the clipboard's owner for ever:
/// never called on the window's thread, only by `clipboard`'s reader (#418, #661).
pub fn clipboard_text() -> clipboard::Found {
    // Nor in unit tests: the person's clipboard isn't theirs, and tests opening a window that
    // reads it (Download video's) on parallel threads corrupted the heap (Windows' clipboard,
    // opened from two threads at once).
    read_clipboard(offscreen() || cfg!(test), || {
        READER.with(|kept| {
            kept_read(
                &mut kept.borrow_mut(),
                || arboard::Clipboard::new().ok(),
                |c| match c.get_text() {
                    Ok(text) => Ok(Some(Some(text))),
                    // Nothing, or no text, on it.
                    Err(arboard::Error::ContentNotAvailable) => Ok(Some(None)),
                    // Another program holds it a moment.
                    Err(arboard::Error::ClipboardOccupied) => Ok(None),
                    Err(_) => Err(()),
                },
            )
        })
    })
    .map_or(clipboard::Found::Unread, clipboard::Found::Holds)
}

thread_local! {
    /// Each reading thread's own connection to the clipboard, made once and kept (the
    /// monitor reads every second). Made at every read, it logged arboard's fallback warning
    /// every second on GNOME's Wayland, which has no data-control protocol (2.1.0's Ubuntu
    /// logs: thousands of lines an hour, a crash report's log tail nothing else).
    static READER: std::cell::RefCell<Option<arboard::Clipboard>> =
        const { std::cell::RefCell::new(None) };
}

/// Read through the connection kept in `slot`, made by `make` when there is none; a read that
/// fails (`Err`: the connection broke) drops it, and the next read makes a new one.
fn kept_read<C, T>(
    slot: &mut Option<C>,
    make: impl FnOnce() -> Option<C>,
    read: impl FnOnce(&mut C) -> Result<Option<T>, ()>,
) -> Option<T> {
    if slot.is_none() {
        *slot = make();
    }
    match read(slot.as_mut()?) {
        Ok(got) => got,
        Err(()) => {
            *slot = None;
            None
        }
    }
}

/// How long a read or write of the clipboard waits for the one under way in this process.
/// Ours take milliseconds; one that waits on a program that owns the clipboard and hangs
/// (#418) is given up on, so the window's thread is never held by it for longer.
const CLIPBOARD_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// One use of the clipboard at a time in the whole process, egui's copy and paste included
/// (the same lock, `egui_winit::clipboard::lock_system_clipboard`): Windows lets the threads
/// of a process open it at the same time, and two reads at once (the clipboard monitor's and
/// Add URL's) corrupted the heap and ended DDM (#629). None: the wait ran out.
fn clipboard_lock() -> Option<egui_winit::clipboard::SystemClipboardLock> {
    let lock = egui_winit::clipboard::lock_system_clipboard(CLIPBOARD_WAIT);
    if lock.is_none() {
        tracing::warn!("clipboard: still in use elsewhere in DDM, not read or written");
    }
    lock
}

fn read_clipboard<T>(off: bool, read: impl FnOnce() -> Option<T>) -> Option<T> {
    if off {
        return None;
    }
    let _lock = clipboard_lock()?;
    read()
}

/// Put `text` on the clipboard (egui hands it to the system after the frame). An off-screen
/// run leaves the clipboard alone and logs what it would have copied, for a check to read.
pub fn copy_text(ctx: &egui::Context, text: String) {
    if let Some(text) = write_clipboard(offscreen(), text) {
        ctx.copy_text(text);
    }
}

/// [`copy_text`] at once, outside a frame; whether the clipboard took it (off-screen: logged,
/// and true).
pub fn set_clipboard(text: &str) -> bool {
    match write_clipboard(offscreen(), text.to_owned()) {
        Some(text) => clipboard_lock().is_some_and(|_lock| {
            arboard::Clipboard::new()
                .and_then(|mut c| c.set_text(text))
                .is_ok()
        }),
        None => true,
    }
}

fn write_clipboard(off: bool, text: String) -> Option<String> {
    if off {
        tracing::info!("clipboard (off-screen, not copied): {text}");
        None
    } else {
        Some(text)
    }
}

/// Where [`offscreen`] puts the main window: far off the screens, or at `MDM_OFFSCREEN_AT=x,y`.
/// That is for a machine whose screen nobody watches (the docs screenshots on GitHub's runner,
/// .github/workflows/docs-shots.yml): there the software OpenGL (Mesa's llvmpipe) presents
/// through GDI, which draws nothing off the screens.
pub fn offscreen_at() -> [f32; 2] {
    std::env::var("MDM_OFFSCREEN_AT")
        .ok()
        .and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some([x.trim().parse().ok()?, y.trim().parse().ok()?])
        })
        .unwrap_or([-20000.0, -20000.0])
}

/// A window's builder as [`offscreen`] wants it; unchanged otherwise. Dialogs open centred on
/// the main window, so they are off the screens with it.
pub fn quiet(builder: egui::ViewportBuilder) -> egui::ViewportBuilder {
    if offscreen() {
        builder.with_active(false).with_taskbar(false)
    } else {
        builder
    }
}

/// The application's name to the desktop on Linux: Wayland's app id and X11's window class of
/// every window of ours ([`window_builder`]). The desktop matches a window to the desktop entry
/// with that name, or whose `StartupWMClass=` says it (tools/installer/build-linux.sh), so DDM
/// pinned to the dock is the launcher's, whatever an AppImage manager named the entry.
pub const APP_ID: &str = "dannexdownloadmanager";

/// A new window's builder: every window of ours starts from it, so each carries [`APP_ID`]. A
/// dialog without it had no app id on Wayland, and the dock showed it apart from DDM. Windows
/// and macOS have no such name: nothing changes there.
pub fn window_builder() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default().with_app_id(APP_ID)
}

/// How this start shows the main window (#226).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// In front, as a start by the user does.
    Shown,
    /// Hidden ([`starts_hidden`]: started with the session, or for a download handed over):
    /// downloads, queues and the Scheduler running. It stays in the notification area once DDM's
    /// icon is there, or shows minimized if none comes (app.rs `at_login`, decided there alone).
    Hidden,
    /// Hidden where a window can't be hidden (Wayland): minimized.
    Minimized,
}

/// How a start shows the main window: `hidden` when it waits out of sight ([`starts_hidden`]),
/// `can_hide` where a window can be hidden (not on Wayland).
fn start_mode(hidden: bool, can_hide: bool) -> Start {
    match (hidden, can_hide) {
        (false, _) => Start::Shown,
        (true, true) => Start::Hidden,
        (true, false) => Start::Minimized,
    }
}

/// Whether a start with command `cmd` leaves the main window where IDM leaves its own, in the
/// notification area: started with the session (the startup entries' [`mdm_ipc::STARTUP`], which
/// the browser's native host passes too when it starts DDM for a download it hands over), or for
/// a download (`/d`, a magnet link or a .torrent file from the system): only that download's
/// window opens (Download File Info, Add torrent, its progress window), on top. `/show` asks for
/// a window by name, the main window first.
fn starts_hidden(cmd: &mdm_ipc::Command) -> bool {
    cmd.startup || ((cmd.url.is_some() || !cmd.play.is_empty()) && cmd.show.is_none())
}

/// Started only to play files (a video opened from the system, no DDM running): it quits once
/// the player closes, unless its window was opened or a download runs (`App::player_tick`).
pub static PLAY_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a window can be hidden here (Wayland can't hide one: it can only be minimized).
fn can_hide() -> bool {
    #[cfg(target_os = "linux")]
    return !unix::on_wayland();
    #[cfg(not(target_os = "linux"))]
    true
}

/// Whether the main window can wait hidden in the notification area (Options' tooltip): a tray
/// shows DDM's icon (Linux: a tray host is there, #59) and the window can be hidden.
pub fn can_start_in_tray() -> bool {
    can_hide() && tray::available()
}

fn main() -> std::process::ExitCode {
    renderer::mark_start();
    // PAC's myIpAddress from the routing table, not a UDP socket (a firewall prompt, #35).
    #[cfg(windows)]
    mdm_engine::net::set_source_lookup(win32::source_address);
    // And its sockets held to one adapter by its index (several internet connections at once).
    #[cfg(windows)]
    mdm_engine::net::set_interface_pin(win32::hold_to_interface);
    // dannexdownloadmanager-cli's commands (crates/cli): its launcher starts this program for
    // them. Nothing of the app's runs: no window, instance, crash monitor or crash log.
    if let Some(cli) = mdm_cli::launched(std::env::args_os().collect()) {
        // The default browser's User-Agent (#668): a command's download starts at once, so it
        // waits for it a moment (Windows reads it from the registry; Linux and macOS may ask the
        // browser its version). Only `get` and `resume` download with it: the others don't wait.
        let found = defaultbrowser::start();
        if mdm_cli::downloads(&cli.args) {
            defaultbrowser::wait(&found, std::time::Duration::from_secs(3));
        }
        // A windowed program has no console: the launcher's, unless the output goes to a file
        // or a pipe. On Linux and macOS the launcher became this process, terminal and all.
        #[cfg(windows)]
        win32::cli_console(cli.launcher);
        // Downloads go as the app's own: Options' proxy, DNS, network adapter and User-Agent,
        // and through the debrid accounts of Options → Accounts (#44).
        return mdm_cli::main_with(cli.args, Some(&cliside::CliSide));
    }
    // The Windows uninstaller, when the user chose to remove the data too: DDM's sign-ins leave
    // the system's keychain with it (#44).
    if std::env::args().nth(1).as_deref() == Some("--forget-sign-ins") {
        return secrets::forget_all();
    }
    // The Windows setup's step that gets the video helpers (autohelpers.rs): no window, no
    // instance, its progress on the standard output.
    if std::env::args().nth(1).as_deref() == Some(autohelpers::SWITCH) {
        return autohelpers::setup_main();
    }
    // The build's step that fills the helpers shipped with DDM (tools/installer/build.ps1): no
    // window, no instance, no data folder.
    if std::env::args().nth(1).as_deref() == Some(autohelpers::SHIP) {
        return autohelpers::ship_main();
    }
    // The local time's offset, asked on a thread of its own from now on (#536).
    clock::start();
    // A server (#157): the app without a window.
    let all: Vec<String> = std::env::args().skip(1).collect();
    let code = if headless::asked(&all) {
        headless::main(all)
    } else {
        match app() {
            Ok(()) => std::process::ExitCode::SUCCESS,
            // As `main` returning the error would.
            Err(e) => {
                eprintln!("Error: {e:?}");
                std::process::ExitCode::FAILURE
            }
        }
    };
    // The log's last lines, still on their way to the file (its own thread, #513).
    mdm_crash::logs::flush(LOG_AT_THE_END);
    code
}

/// How long DDM's end waits for its log's last lines (a disk that holds them longer loses them).
const LOG_AT_THE_END: std::time::Duration = std::time::Duration::from_secs(2);

/// How long `/exit` waits for the running copy to have quit (it saves its list and stops its
/// downloads first; the Windows setup waits longer still, tools/installer/mdm.iss).
const EXIT_WAIT: std::time::Duration = std::time::Duration::from_secs(45);

/// `/exit` (the Windows setup before it replaces or removes the program, a script): the running
/// copy saves its list and quits, its downloads stopped where they can resume; this returns once
/// it has, crash monitor and all, or after `wait`. Starts nothing when none runs.
///
/// Told by its exit event first (Windows, win32.rs): that needs no file, so it reaches the copy
/// when this process can't read the ipc.json the copy wrote (started from a packaged app, whose
/// files Windows keeps apart; an administrator's uninstaller). Else by the command channel (a
/// copy of Dannex 2.0.1 or earlier, Linux, macOS).
fn exit_running(cmd: &mdm_ipc::Command, wait: std::time::Duration) {
    let until = std::time::Instant::now() + wait;
    let pause = || std::thread::sleep(std::time::Duration::from_millis(100));
    #[cfg(windows)]
    if let Some(name) = mdm_ipc::exit_signal_name()
        && win32::signal_exit(&name)
    {
        while win32::exit_signal_held(&name) && std::time::Instant::now() < until {
            pause();
        }
        return;
    }
    // Told until it has heard it (a copy just started opens its channel first, a busy one may
    // answer late), or is gone.
    let _ = mdm_ipc::Handover::new(cmd.clone()).send_waiting(wait, mdm_ipc::instance_held);
    // Quit once its lock on the data folder is free.
    while mdm_ipc::instance_held() && std::time::Instant::now() < until {
        pause();
    }
}

fn app() -> eframe::Result {
    // DDM's crash monitor (crash.rs started it): the report window when the app crashes or
    // freezes; it never becomes DDM's instance.
    let all: Vec<String> = std::env::args().collect();
    if let Some(m) = mdm_crash::MonitorArgs::parse(&all) {
        return crashui::monitor_main(m);
    }

    // A windowed app has no console: record panics in %APPDATA%\dannexdownloadmanager\crash.log.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // tokio's "no thread", caught by launch::blocking (the work runs elsewhere): no crash.
        if launch::expected_panic(info.payload_as_str().unwrap_or_default()) {
            return;
        }
        if let Some(dir) = mdm_ipc::data_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let bt = std::backtrace::Backtrace::force_capture();
            let _ = std::fs::write(dir.join("crash.log"), format!("{info}\n\n{bt}"));
        }
        default_hook(info);
    }));

    // IDM-style command line; hand it to a running instance if there is one.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = mdm_ipc::parse_args(&args);
    // Started by an update (update.rs): the old copy may still be closing; this one waits for
    // it rather than handing it anything.
    let after_update = args.iter().any(|a| a.eq_ignore_ascii_case(update::UPDATED));
    let handed = mdm_ipc::Handover::new(cmd.clone().unwrap_or_default());
    if !after_update {
        // `/exit` starts nothing: it closes the copy that runs, if one does, and waits for it.
        if let Some(exit) = cmd.as_ref().filter(|c| c.exit) {
            exit_running(exit, EXIT_WAIT);
            return Ok(());
        }
        if handed.send().is_ok() {
            return Ok(());
        }
    }
    // No instance answered. Only one launch may become the instance (two started together
    // would both get here); the other forwards its command once the winner listens.
    let lock = if after_update {
        update::lock_after_update()
    } else {
        mdm_ipc::instance_lock()
    };
    let Some(_instance) = lock else {
        // No copy has it when its folder can't be written in: said, not waited for.
        if let Some((folder, e)) = mdm_ipc::data_problem() {
            cantstart::say(&folder, &e);
            return Ok(());
        }
        // The same hand-over: a copy that has it already takes it once.
        let _ = handed.send_waiting(std::time::Duration::from_secs(10), || true);
        return Ok(());
    };
    // The start's steps, in ms after `main` began (the log's "starting" line).
    let mut steps: Vec<(&str, u128)> = vec![("instance", renderer::started_ms())];
    #[cfg(windows)]
    win32::mark_running();
    // Started with the session (#226), or for a download handed over: in the notification area,
    // not in front; only the download's own window opens.
    let start = start_mode(cmd.as_ref().is_some_and(starts_hidden), can_hide());
    let at_login = cmd.as_ref().is_some_and(|c| c.startup);
    if cmd
        .as_ref()
        .is_some_and(|c| !c.play.is_empty() && c.url.is_none() && !c.startup)
    {
        PLAY_ONLY.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    // This launch is DDM: its fonts are looked up while the rest starts (only the instance pays
    // for them, not a launch that hands its command over).
    theme::prepare_fonts();
    steps.push(("fonts", renderer::started_ms()));
    // And the file icons' themes (Linux: gsettings), off the window's thread.
    #[cfg(target_os = "linux")]
    unix::prepare_file_icons();
    // What an earlier update set aside (old programs, a Mac's old app, downloaded files), on a
    // thread of its own: it walks the program's folder, which nothing at the start waits for.
    let _ = std::thread::Builder::new()
        .name("ddm-tidy".into())
        .spawn(update::tidy);
    steps.push(("tidied", renderer::started_ms()));
    // The command channel opens now, before the window: the browser's host that started DDM
    // waits for it, and what arrives meanwhile is handled at the first frame. Without it the
    // app still works; it just can't receive commands.
    let (tx, commands) = std::sync::mpsc::channel();
    if let Some(cmd) = cmd {
        let _ = tx.send(mdm_ipc::Incoming::new(cmd));
    }
    let window: std::sync::Arc<std::sync::OnceLock<egui::Context>> = Default::default();
    let wake = window.clone();
    let wake: std::sync::Arc<dyn Fn() + Send + Sync> = std::sync::Arc::new(move || {
        if let Some(ctx) = wake.get() {
            ctx.request_repaint();
            // Taken at once, though the main window is in the notification area (#3): eframe
            // holds a hidden window's passes 100 ms apart.
            starttime::nudge();
        }
    });
    #[cfg(unix)]
    let wake_to_end = wake.clone();
    // The remote control (#141) sends its commands down the same channel.
    let sink = mdm_ipc::Sink::new(tx.clone(), wake.clone());
    // macOS: a click on DDM's icon in the Dock brings its window back.
    #[cfg(target_os = "macos")]
    unix::on_reopen(tx.clone(), wake.clone());
    // A .torrent opened in Finder, a magnet link clicked: macOS tells the app, not its command
    // line.
    #[cfg(target_os = "macos")]
    unix::receive_opened(sink.clone());
    // A browser's download handed back to it (#376) is answered on the channel's own thread.
    let _ = mdm_ipc::serve_gated(tx, move || wake(), Some(handback::gate()));
    steps.push(("channel", renderer::started_ms()));
    // `/exit` without the channel: the Windows setup's way to close DDM (win32.rs). Linux and
    // macOS have no such need: their packages replace a running program's files, and `/exit`
    // there goes through the channel, which nothing keeps apart.
    #[cfg(windows)]
    if let Some(name) = mdm_ipc::exit_signal_name() {
        let sink = sink.clone();
        win32::listen_for_exit(&name, move || {
            tracing::info!("exit asked by its signal (/exit, the setup)");
            sink.send(mdm_ipc::Command {
                exit: true,
                ..Default::default()
            });
        });
    }

    // Downloads run on a Tokio runtime; the UI thread only reads snapshots.
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let handle = rt.handle().clone();
    // Logout and shutdown, told by signals: the window saves and ends (ending.rs). Windows tells
    // the window itself.
    #[cfg(unix)]
    unix::on_session_end(&handle, move || ending::ask(&*wake_to_end));
    // Work its pool can't start a thread for later (the system out of memory) goes there.
    launch::keep_spare();
    // This thread draws the windows: the threads it asks for are started beside it from now on,
    // so a system slow to give one never holds the window (#11).
    launch::window_thread();
    steps.push(("runtime", renderer::started_ms()));
    // Unfinished downloads' files go in DDM's own temporary folder (mdm_engine::naming's notes).
    store::use_own_temp_dir();
    // The list and settings, read before the window opens: it comes back where it was left.
    let before_load = renderer::started_ms();
    let mut loaded = store::load();
    loaded.interrupted.restarted = after_update;
    let loaded_at = renderer::started_ms();
    // View → Interface size (#262), or MDM_ZOOM=2 (everything drawn twice as large: sharp 2×
    // screenshots, the windows' sizing at high display scaling). The window is made before the
    // zoom applies: its sizes are given zoomed here.
    let z = scale::startup(loaded.settings.interface_size);
    theme::init_smooth_text(loaded.settings.smooth_text);
    // The log (release builds too) and the crash monitor.
    if let Some(data) = mdm_ipc::data_dir() {
        mdm_crash::logs::init(&data, mdm_crash::logs::APP);
        tracing::info!(
            "Dannex Download Manager {} ({}) starting; start time: {}, the list read from {} to \
             {} ms after start ({} downloads)",
            help::VERSION,
            help::COMMIT,
            steps
                .iter()
                .map(|(what, ms)| format!("{what} {ms}"))
                .collect::<Vec<_>>()
                .join(", "),
            before_load,
            loaded_at,
            loaded.items.len()
        );
    }
    // The default browser, looked for once on a thread of its own (logged): its User-Agent is
    // the one links added by hand go with (#668).
    defaultbrowser::start();
    if let Some(data) = mdm_ipc::data_dir() {
        crash::start(
            &data,
            crash::session(
                loaded.settings.language.as_deref().unwrap_or("system"),
                loaded.settings.dark_mode_support,
            ),
            at_login,
        );
    }
    // Linux: the libraries the window loads when it opens (#265). Without them it can't open
    // (winit stopped at start): DDM says what's missing, in its language, and how to install it.
    #[cfg(target_os = "linux")]
    {
        i18n::set_lang(loaded.settings.language.as_deref());
        let ws = unix::window_system();
        if !ws.missing.is_empty() {
            crash::clean_exit();
            unix::tell_window_failed(&unix::missing_text(&ws.missing, true));
            std::process::exit(1);
        }
        if !ws.x11_missing.is_empty() {
            let text = unix::missing_text(&ws.x11_missing, false);
            eprintln!("{text}");
            tracing::warn!("{text}");
        }
    }
    // Secrets from before (sealed, or kept as they were) go to the system's keychain now; the
    // list is saved with their references once it holds them (secrets.rs, #44).
    let _ = loaded.settings.for_disk();
    use dialogs::places::Spot;
    #[cfg(unix)]
    use unix::on_a_screen;
    #[cfg(windows)]
    use win32::on_a_screen;
    let (size, spot) = (scale::test_zoom().is_none() && !offscreen())
        .then_some(&loaded.settings)
        .and_then(|s| {
            let pixels = s.window_pixels.filter(|_| cfg!(windows));
            dialogs::places::main_opens(s.window, pixels, on_a_screen)
        })
        .unwrap_or(([930.0 * z, 470.0 * z], Spot::Anywhere));
    let mut viewport = quiet(
        window_builder()
            .with_title(MAIN_TITLE)
            .with_inner_size(size)
            .with_min_inner_size([600.0 * z, 300.0 * z])
            .with_maximized(loaded.settings.window_maximized && !offscreen())
            .with_icon(app_icon()),
    );
    if let Spot::Point(at) = spot {
        viewport = viewport.with_position(at);
    }
    if offscreen() {
        viewport = viewport.with_position(offscreen_at());
    }
    // Hidden from its first frame on (eframe keeps a root window built hidden so), until the
    // app knows whether its tray icon is shown (app.rs at_login).
    if start == Start::Hidden {
        tracing::info!("started hidden (with the session, or for a download handed over)");
        viewport = viewport.with_visible(false);
    }
    // OpenGL or Direct3D (View → Draw with, #89), the other one when it can't start.
    let plan = renderer::plan(
        loaded.settings.renderer,
        renderer::overridden(&args).as_deref(),
        renderer::failed_before(),
    );
    let options = || eframe::NativeOptions {
        viewport: viewport.clone(),
        // Linux: X11 (XWayland) over Wayland when both are there, so menus open where clicked.
        #[cfg(target_os = "linux")]
        event_loop_builder: unix::event_loop_hook(),
        ..Default::default()
    };
    let result = renderer::run("dannexdownloadmanager", &plan, options, move |cc| {
        // Elsewhere the window manager keeps windows on the screens there are.
        #[cfg(windows)]
        {
            win32::set_main_window(cc);
            win32::watch_screens();
            win32::watch_look(&cc.egui_ctx);
        }
        // Still hidden: it shows there, maximized on that monitor when it was left so.
        #[cfg(windows)]
        if let Spot::Pixel(at) = spot {
            win32::open_at(MAIN_TITLE, at, size);
        }
        scale::start(&cc.egui_ctx, z);
        let _ = window.set(cc.egui_ctx.clone());
        clipboard::wake(&cc.egui_ctx);
        renderer::test_slow_start();
        ending::Shared::new(app::App::new(
            &cc.egui_ctx,
            handle,
            commands,
            sink,
            loaded,
            start,
        ))
    });
    crash::clean_exit();
    result
}

#[cfg(test)]
mod tests {
    /// Every window carries the name the desktop entry gives the dock: none is made any other
    /// way (a menu's and the drop target's builder too).
    #[test]
    fn every_window_says_whose_it_is() {
        use super::APP_ID;
        assert_eq!(super::window_builder().app_id.as_deref(), Some(APP_ID));
        let popup = crate::chrome::popup_viewport("x");
        assert_eq!(popup.app_id.as_deref(), Some(APP_ID));
        let script = include_str!("../../../tools/installer/build-linux.sh");
        assert!(script.contains(&format!("StartupWMClass={APP_ID}\n")));
        assert!(script.contains(&format!("/applications/{APP_ID}.desktop")));
        // Written apart, so that this file is not a match of its own.
        let made = ["ViewportBuilder", "::default()"].concat();
        let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut found = Vec::new();
        while let Some(dir) = folders.pop() {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let code = text.split("#[cfg(test)]").next().unwrap_or_default();
                    found.extend(
                        code.lines()
                            .filter(|l| l.contains(&made) && !l.contains(".with_app_id(APP_ID)"))
                            .map(|l| format!("{}: {}", path.display(), l.trim())),
                    );
                }
            }
        }
        assert!(found.is_empty(), "use crate::window_builder(): {found:#?}");
    }

    use super::{Start, start_mode};

    /// The tests that take the process-wide clipboard lock, one at a time: they run in parallel
    /// in one process, and the reads of one waited out the others' (more than the 500 ms a read
    /// waits), so a read meant to go through came back empty.
    static CLIPBOARD_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn clipboard_test() -> std::sync::MutexGuard<'static, ()> {
        CLIPBOARD_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The clipboard reader keeps its connection: one made for the first read serves every
    /// later one (2.1.0 made one each second, and GNOME's Wayland logged a warning each time);
    /// an empty clipboard keeps it, a broken read drops it and the next read makes a new one.
    #[test]
    fn the_clipboard_connection_is_made_once_and_kept() {
        let mut slot: Option<u32> = None;
        let mut made = 0;
        let mut make = || {
            made += 1;
            Some(made)
        };
        for _ in 0..5 {
            assert_eq!(
                super::kept_read(&mut slot, &mut make, |c| Ok(Some(*c))),
                Some(1)
            );
        }
        assert_eq!(
            super::kept_read(&mut slot, &mut make, |_| Ok::<Option<u32>, ()>(None)),
            None
        );
        assert_eq!(slot, Some(1), "an empty clipboard keeps the connection");
        assert_eq!(
            super::kept_read(&mut slot, &mut make, |_| Err::<Option<u32>, ()>(())),
            None
        );
        assert_eq!(slot, None, "a broken read drops it");
        assert_eq!(
            super::kept_read(&mut slot, &mut make, |c| Ok(Some(*c))),
            Some(2),
            "and the next read makes a new one"
        );
        // None made (no clipboard on this system): nothing read, asked again next time.
        let mut none: Option<u32> = None;
        assert_eq!(super::kept_read(&mut none, || None, |c| Ok(Some(*c))), None);
    }

    /// Started with the session (#226): hidden (the tray decided by the app), or minimized
    /// where a window can't be hidden; a start by the user shows the window.
    #[test]
    fn a_start_with_the_session_waits_in_the_tray() {
        assert_eq!(start_mode(true, true), Start::Hidden);
        assert_eq!(start_mode(true, false), Start::Minimized);
        assert_eq!(start_mode(false, true), Start::Shown);
        assert_eq!(start_mode(false, false), Start::Shown);
    }

    /// The owner's report (0.6.5): a browser download brought up Download File Info and the main
    /// window at once. DDM not running, the browser's host starts it (with the startup entries'
    /// argument) before handing the download over, and a command line's download starts it too:
    /// the main window waits in the notification area, as IDM's does; only the download's window
    /// opens. A plain start, a `/s` and `/show` show it.
    #[test]
    fn a_start_for_a_download_leaves_the_main_window_in_the_tray() {
        let parsed = |a: &[&str]| {
            let args: Vec<String> = a.iter().map(|s| s.to_string()).collect();
            mdm_ipc::parse_args(&args)
        };
        let hidden = |a: &[&str]| parsed(a).as_ref().is_some_and(super::starts_hidden);
        assert!(
            hidden(&[mdm_ipc::STARTUP]),
            "the startup entries, the browser's host"
        );
        assert!(hidden(&["/d", "https://example.org/a.zip"]));
        assert!(hidden(&["/d", "https://example.org/a.zip", "/n"]));
        assert!(hidden(&["magnet:?xt=urn:btih:abc"]));
        assert!(hidden(&[r"C:\dl\x.torrent"]));
        assert!(!hidden(&[]), "a plain start");
        assert!(!hidden(&["/s"]));
        assert!(!hidden(&["/show", "options"]));
        assert!(!hidden(&[
            "/d",
            "https://example.org/a.zip",
            "/show",
            "addurl"
        ]));
    }

    /// An off-screen run neither reads the clipboard (Add URL, Batch, the clipboard monitor…)
    /// nor writes it (Copy magnet link, Copy…): it logs what it would have copied.
    #[test]
    fn offscreen_runs_leave_the_clipboard_alone() {
        let _one = clipboard_test();
        let mut asked = false;
        let got = super::read_clipboard(true, || {
            asked = true;
            Some("https://meet.example/abc")
        });
        assert_eq!(got, None);
        assert!(!asked, "the clipboard isn't even opened");
        assert_eq!(super::read_clipboard(false, || Some("x")), Some("x"));
        assert_eq!(
            super::write_clipboard(true, "magnet:?xt=urn:btih:ab".into()),
            None
        );
        assert_eq!(
            super::write_clipboard(false, "magnet:?xt=urn:btih:ab".into()),
            Some("magnet:?xt=urn:btih:ab".into())
        );
    }

    /// #629: two reads of the clipboard at the same moment (the clipboard monitor's thread and
    /// Add URL on the window's) corrupted the heap. Every read waits for the one under way.
    #[test]
    fn clipboard_reads_are_one_at_a_time() {
        let _one = clipboard_test();
        use std::sync::atomic::{AtomicUsize, Ordering};
        let inside = std::sync::Arc::new(AtomicUsize::new(0));
        let most = std::sync::Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let (inside, most) = (inside.clone(), most.clone());
                std::thread::spawn(move || {
                    for _ in 0..25 {
                        super::read_clipboard(false, || {
                            let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                            most.fetch_max(now, Ordering::SeqCst);
                            std::thread::sleep(std::time::Duration::from_millis(1));
                            inside.fetch_sub(1, Ordering::SeqCst);
                            None::<String>
                        });
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(most.load(Ordering::SeqCst), 1, "reads at the same moment");
    }

    /// #629 on the real clipboard: several threads read it at once for a few seconds, and the
    /// process lives. Ignored by default (it reads the clipboard of the person at the computer;
    /// it never writes it, and what it reads is dropped unseen):
    /// `cargo test -p mdm-app --bin dannexdownloadmanager -- --ignored real_clipboard`.
    #[test]
    #[ignore = "reads the real clipboard"]
    fn real_clipboard_reads_from_many_threads_live() {
        let _one = clipboard_test();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let threads: Vec<_> = (0..6)
            .map(|_| {
                std::thread::spawn(move || {
                    let mut reads = 0u32;
                    while std::time::Instant::now() < until {
                        std::hint::black_box(super::clipboard_text());
                        reads += 1;
                    }
                    reads
                })
            })
            .collect();
        let reads: u32 = threads.into_iter().map(|t| t.join().unwrap()).sum();
        assert!(reads > 0);
    }
}
