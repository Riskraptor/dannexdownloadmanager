//! The remote control's side in the app (#141; the server is crates/remote): starting it as
//! Options says, the page's texts from the app's catalogs, and the torrents a paired device
//! sends while their files are looked up. The page's own English texts are listed here, so
//! tools/i18n/extract.py puts them in the catalog; a test keeps the list and the page in step.

use std::sync::{Arc, Mutex};

use crate::model::Category;
use crate::settings::Settings;

/// The remote control for `settings`, started (or not) as they say. None without a data folder.
pub fn start(
    rt: &tokio::runtime::Handle,
    sink: mdm_ipc::Sink,
    settings: &Settings,
) -> Option<mdm_remote::Remote> {
    let dir = mdm_ipc::data_dir()?.join("remote");
    let texts: mdm_remote::Texts = Arc::new(|langs: &str| page_texts(langs));
    let remote = mdm_remote::Remote::new(rt.clone(), dir, sink, texts);
    if let Some(t) = test_mdns() {
        remote.set_mdns(t);
    }
    apply(&remote, settings);
    Some(remote)
}

/// The changes to what listens on the network, remote control's and LAN Boost's (which answers on
/// its listener), one after the other beside the window: the system is asked for its adapters and
/// the certificate read from the disk, which can take seconds.
pub static LISTENERS: crate::launch::Line = crate::launch::Line::new("listeners", 1);

/// Listen, and be reached from anywhere, as `settings` say; the window is woken to show it.
pub fn apply(remote: &mdm_remote::Remote, settings: &Settings) {
    let (remote, reach) = (remote.clone(), reach(settings));
    let config = config(settings);
    LISTENERS.add(move || {
        remote.set_reach(reach);
        remote.apply(config);
        remote.wake();
    });
}

/// [`apply`] with a listener alone changed (a draft's, in Options).
pub fn listen(remote: &mdm_remote::Remote, config: mdm_remote::Config) {
    let remote = remote.clone();
    LISTENERS.add(move || {
        remote.apply(config);
        remote.wake();
    });
}

/// The aria2-compatible endpoint for `settings` (Options → Remote → aria2 programs...), started
/// or not as they say.
pub fn start_aria2(
    rt: &tokio::runtime::Handle,
    sink: mdm_ipc::Sink,
    settings: &Settings,
) -> mdm_remote::aria2::Aria2 {
    let aria2 = mdm_remote::aria2::Aria2::new(rt.clone(), Arc::new(sink));
    aria2.apply(aria2_config(settings));
    aria2
}

/// Where and whether the aria2 endpoint listens, as `settings` say.
pub fn aria2_config(settings: &Settings) -> mdm_remote::aria2::Config {
    mdm_remote::aria2::Config {
        on: settings.aria2_on,
        port: settings.aria2_port,
        secret: settings.aria2_secret.clone(),
        lan: settings.aria2_lan,
    }
}

/// The relay `typed` names (`remote_relay`, Options → Remote → Files and reach → Relay server):
/// a relay's http or https address; None for anything else, empty included (iroh's public
/// relays then).
pub fn own_relay(typed: &str) -> Option<url::Url> {
    url::Url::parse(typed.trim())
        .ok()
        .filter(|u| matches!(u.scheme(), "https" | "http"))
}

/// Reach from anywhere as `settings` say: on or off, iroh's public relays or the user's own
/// (`remote_relay`). Off while a network adapter is chosen: iroh opens its own connections (the
/// relays', its names' look-ups, the holes in the routers) and can't be held to one adapter, and
/// nothing may go around it. `MDM_REACH=loopback` (tests, off-screen copies): on 127.0.0.1 only, no
/// relay but one of the test's own on this computer, nothing published, so nothing reaches the
/// network.
pub fn reach(settings: &Settings) -> mdm_remote::reach::Settings {
    let mut config = mdm_reach::Config {
        relays: own_relay(&settings.remote_relay)
            .map_or(mdm_reach::Relays::Public, mdm_reach::Relays::Own),
        ..mdm_reach::Config::default()
    };
    if std::env::var("MDM_REACH").is_ok_and(|v| v == "loopback") {
        let here = |u: &url::Url| match u.host() {
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
            None => false,
        };
        if !matches!(&config.relays, mdm_reach::Relays::Own(u) if here(u)) {
            config.relays = mdm_reach::Relays::Off;
        }
        config.loopback = true;
        config.lookup = false;
    }
    mdm_remote::reach::Settings {
        on: settings.remote_anywhere && settings.net_adapter.trim().is_empty(),
        config,
    }
}

/// Tests and screenshots: `MDM_MDNS=127.0.0.1:41011>127.0.0.1:41012` has two copies of DDM on
/// this computer find each other by name there (from the first address, to the others), never
/// on the network.
fn test_mdns() -> Option<mdm_mdns::Transport> {
    let v = std::env::var("MDM_MDNS").ok()?;
    let (bind, to) = v.split_once('>')?;
    let bind: std::net::SocketAddr = bind.trim().parse().ok()?;
    let peers: Vec<std::net::SocketAddr> = to
        .split(',')
        .filter_map(|a| a.trim().parse().ok())
        .collect();
    (bind.ip().is_loopback() && peers.iter().all(|a| a.ip().is_loopback()))
        .then_some(mdm_mdns::Transport::Unicast { bind, peers })
}

/// The page's address as people open it (`DDM_REMOTE_URL`, #157): a container's own address
/// isn't the server's.
pub fn public_url() -> Option<String> {
    let url = mdm_ipc::env_var("REMOTE_URL")?;
    let url = url.trim();
    url.starts_with("https://").then(|| url.to_owned())
}

/// The names `--hosts` gave a headless run (#157), over `DDM_REMOTE_HOSTS`.
static HOSTS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Use `hosts` (names separated by commas) as [`config`]'s extra names.
pub fn set_hosts(hosts: Option<&str>) {
    if let Some(h) = hosts {
        let _ = HOSTS.set(h.to_owned());
    }
}

/// Where and whether to listen, from `settings`; `DDM_REMOTE_HOSTS` (names separated by commas)
/// adds the names a request may use besides the addresses (a server's, a reverse proxy's).
pub fn config(settings: &Settings) -> mdm_remote::Config {
    let hosts = HOSTS
        .get()
        .cloned()
        .or_else(|| mdm_ipc::env_var("REMOTE_HOSTS"))
        .unwrap_or_default()
        .split(',')
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| !h.is_empty())
        .collect();
    mdm_remote::Config {
        on: settings.remote_on,
        port: settings.remote_port,
        listen: settings.remote_listen.clone(),
        hosts,
    }
}

/// The page's own texts (crates/remote/web), English as written there.
const PAGE: &[&str] = &[
    // i18n: remote control page (on a phone): its menu's button
    crate::i18n::mark("More"),
    // i18n: remote control page (on a phone): menu command: unpair this phone or computer from DDM
    crate::i18n::mark("Forget this device"),
    // i18n: remote control page (on a phone): title of the pairing screen
    crate::i18n::mark("Pair with Dannex Download Manager"),
    // i18n: remote control page (on a phone): how to pair; "Options", "Remote" and "Pair a device" are DDM's dialog, tab and button
    crate::i18n::mark(
        "On the computer, open Options, then Remote, and click Pair a device. Enter the code it shows.",
    ),
    // i18n: remote control page (on a phone): label of the pairing code's box (8 digits)
    crate::i18n::mark("Code"),
    // i18n: remote control page (on a phone): label of the box naming this phone (shown in DDM's list of paired devices)
    crate::i18n::mark("This device's name"),
    // i18n: remote control page (on a phone): button: pair this phone with DDM
    crate::i18n::mark("Pair"),
    // i18n: remote control page (on a phone): label of the box where a download's address or a magnet link is typed
    crate::i18n::mark("Address or magnet link"),
    // i18n: remote control page (on a phone): button that picks a .torrent file on the phone
    crate::i18n::mark(".torrent file"),
    // i18n: remote control page (on a phone): what the ".torrent file" button does (screen readers)
    crate::i18n::mark("Choose a .torrent file"),
    // i18n: remote control page (on a phone): label of the category choice for a new download
    crate::i18n::mark("Category"),
    // i18n: remote control page (on a phone): label of the choice: start the new download now, or let it wait in a queue
    crate::i18n::mark("When"),
    // i18n: remote control page (on a phone): button: add the download
    crate::i18n::mark("Add"),
    // i18n: remote control page (on a phone): tab: every download
    crate::i18n::mark("All"),
    // i18n: remote control page (on a phone): tab: downloads not finished yet
    crate::i18n::mark("Unfinished"),
    // i18n: remote control page (on a phone): tab: downloads finished
    crate::i18n::mark("Finished"),
    // i18n: remote control page (on a phone): the list shown is empty
    crate::i18n::mark("No downloads here."),
    // i18n: remote control page (on a phone): checkbox when removing a download: delete its file from the computer too
    crate::i18n::mark("Delete the file too"),
    crate::i18n::mark("Cancel"),
    // i18n: remote control page (on a phone): button: remove a download from the list
    crate::i18n::mark("Remove"),
    // i18n: remote control page (on a phone): pairing failed; {n} = how many more codes may be tried
    crate::i18n::mark("Wrong code. Tries left: {n}"),
    // i18n: remote control page (on a phone): pairing failed and the code is void now
    crate::i18n::mark("Wrong code. Show a new code in DDM and try again."),
    // i18n: remote control page (on a phone): no pairing code is shown in DDM; "Pair a device" is DDM's button
    crate::i18n::mark("DDM shows no code now. Click Pair a device there first."),
    // i18n: remote control page (on a phone): codes were tried too fast
    crate::i18n::mark("Wait a moment, then try again."),
    // i18n: remote control page (on a phone): DDM can't be reached while pairing
    crate::i18n::mark("DDM does not answer. Check that it is running and on the same network."),
    // i18n: remote control page (on a phone): DDM can't be reached now; the page keeps trying by itself
    crate::i18n::mark("DDM does not answer. Trying again..."),
    // i18n: remote control page (on a phone): free disk space on the computer; {size} e.g. "120 GB"
    crate::i18n::mark("{size} free"),
    // i18n: remote control page (on a phone): category choice: the category follows the file's type
    crate::i18n::mark("Automatic (by file type)"),
    // i18n: remote control page (on a phone): "When" choice: start the download at once
    crate::i18n::mark("Start now"),
    // i18n: remote control page (on a phone): "When" choice: the download waits in a queue; {queue} its name
    crate::i18n::mark("Wait in {queue}"),
    // i18n: remote control page (on a phone): button: stop a queue
    crate::i18n::mark("Stop"),
    // i18n: remote control page (on a phone): button: start a download or a queue
    crate::i18n::mark("Start"),
    // i18n: remote control page (on a phone): button: pause a download
    crate::i18n::mark("Pause"),
    // i18n: remote control page (on a phone): progress; {done} and {size} are sizes ("1.2 MB of 7.5 MB")
    crate::i18n::mark("{done} of {size}"),
    // i18n: remote control page (on a phone): an action failed
    crate::i18n::mark("DDM could not do it."),
    // i18n: remote control page (on a phone): question before removing a download; {name} its file name
    crate::i18n::mark("Remove {name} from the list?"),
    // i18n: remote control page (on a phone): the file chosen is too large for a .torrent file
    crate::i18n::mark("This file is too large to be a torrent."),
    // i18n: remote control page (on a phone): a magnet link or .torrent file was added; DDM reads the torrent's files first
    crate::i18n::mark("Added. DDM is reading the torrent: it joins the list in a moment."),
    // i18n: remote control page (on a phone): a magnet link sent to DDM wasn't added: no other computer that shares the torrent answered in time
    crate::i18n::mark(
        "The torrent was not added: nobody who shares it answered. Try again later, or send its .torrent file.",
    ),
    // i18n: remote control page (on a phone): a torrent sent to DDM wasn't added: files of its names are in its folder on the computer, and DDM writes over none of them
    crate::i18n::mark("The torrent was not added: its files are on the computer already."),
    // i18n: remote control page (on a phone): a torrent sent to DDM wasn't added: its list of files couldn't be read
    crate::i18n::mark("The torrent was not added: DDM could not read it."),
    // i18n: remote control page (on a phone): a download was added
    crate::i18n::mark("Added."),
    // i18n: remote control page (on a phone): the address typed isn't one DDM downloads (not http, https, ftp or magnet)
    crate::i18n::mark("DDM cannot download this address."),
    // i18n: remote control page (on a phone): the file chosen isn't a .torrent file
    crate::i18n::mark("This is not a torrent file."),
    // i18n: remote control page (on a phone): adding a download failed
    crate::i18n::mark("DDM could not add it."),
    // i18n: remote control page (on a phone): question before unpairing this phone
    crate::i18n::mark("Forget this device? It needs a new code to connect again."),
    // i18n: remote control page (on a phone): menu command: how to send links to DDM from the phone's other apps (its share menu)
    crate::i18n::mark("Share from other apps"),
    // i18n: remote control page (on a phone): a button closing a notice or a file offered (screen readers, tooltip)
    crate::i18n::mark("Dismiss"),
    // i18n: remote control page (on a phone): after a video was sent in the quality chosen for every video: ask again next time
    crate::i18n::mark("Ask for the quality next time"),
    // i18n: remote control page (on a phone): heading of the files DDM sent to this phone (right-click → Send to phone on the computer)
    crate::i18n::mark("Sent to this phone"),
    // i18n: remote control page (on a phone): button: put what was copied (a link) into the address box and add it
    crate::i18n::mark("Paste"),
    // i18n: remote control page (on a phone): heading of the choice of a video's quality (a video page shared or added)
    crate::i18n::mark("Download this video as"),
    // i18n: remote control page (on a phone): checkbox: the quality chosen is used for every video from now on, without asking
    crate::i18n::mark("Always use this for videos"),
    // i18n: remote control page (on a phone): DDM is installed on the phone as an app; "Share" and "Dannex" as the phone shows them
    crate::i18n::mark("DDM is in this phone's share menu: in any app, tap Share, then Dannex."),
    // i18n: remote control page (on a phone): the phone offers to install DDM's page as an app; "Share" and "Dannex" as the phone shows them
    crate::i18n::mark("Install DDM on this phone. Then, in any app, tap Share, then Dannex."),
    // i18n: remote control page (on a phone): button: install DDM's page as an app on the phone
    crate::i18n::mark("Install"),
    // i18n: remote control page (on an Android phone that trusts DDM): installing the page as an app from the browser's menu; "Install app", "Add to Home screen", "Share" and "Dannex" as the phone shows them
    crate::i18n::mark(
        "In the browser's menu, tap Install app (or Add to Home screen). Then, in any app, tap Share, then Dannex.",
    ),
    // i18n: remote control page (on an Android phone): before the steps installing DDM's certificate
    crate::i18n::mark("First, let this phone trust your DDM (once):"),
    // i18n: remote control page (on a phone): button: download DDM's own certificate (to install it on the phone)
    crate::i18n::mark("Get DDM's certificate"),
    // i18n: remote control page (on an Android phone): where Android installs a certificate; use the names Android shows in the language; "&&" is the menu name's own ampersand (the page shows one)
    crate::i18n::mark(
        "Open Settings, then Security, Encryption && credentials, Install a certificate, CA certificate, and choose the file.",
    ),
    // i18n: remote control page (on an Android phone): the last step; "Install" is the page's button
    crate::i18n::mark("Open this page again: Install shows here."),
    // i18n: remote control page (on a phone): what the certificate is, said plainly
    crate::i18n::mark(
        "The certificate was made by DDM on your computer. It vouches only for addresses on your home network.",
    ),
    // i18n: remote control page (on an iPhone): before the button getting DDM's certificate
    crate::i18n::mark("Let this iPhone trust your DDM (once):"),
    // i18n: remote control page (on an iPhone): where iOS installs and trusts a certificate; use the names iOS shows in the language
    crate::i18n::mark(
        "then Settings, Profile Downloaded, Install; then General, About, Certificate Trust Settings, and turn on Dannex Download Manager.",
    ),
    // i18n: remote control page (on an iPhone): making a Shortcut that sends links to DDM; "Shortcuts", "Open URLs" and "Shortcut Input" as iOS names them
    crate::i18n::mark(
        "In Shortcuts, make a shortcut with the action Open URLs, set to this address followed by Shortcut Input:",
    ),
    // i18n: remote control page (on a phone): button: copy the address shown
    crate::i18n::mark("Copy"),
    // i18n: remote control page (on an iPhone): the shortcut's last step; "Show in Share Sheet" as iOS names it
    crate::i18n::mark("In its details, turn on Show in Share Sheet, and name it Dannex."),
    // i18n: remote control page (on an iPhone): the other way to send a link; "Paste" is the page's button
    crate::i18n::mark("Or copy a link in any app, open this page and tap Paste."),
    // i18n: remote control page (opened on a computer): what sends links there
    crate::i18n::mark("On a computer, DDM's browser extension sends links and videos to DDM."),
    // i18n: remote control page (on a phone): button closing a window
    crate::i18n::mark("Done"),
    // i18n: remote control page (on a phone): the clipboard is empty
    crate::i18n::mark("Nothing to paste."),
    // i18n: remote control page (on a phone): a link shared from another app is being sent
    crate::i18n::mark("Sending to DDM..."),
    // i18n: remote control page (on a phone): a link shared from another app reached DDM
    crate::i18n::mark("Sent to DDM"),
    // i18n: remote control page (on a phone): a link shared waits on the phone until DDM can be reached
    crate::i18n::mark("Waiting for DDM"),
    // i18n: remote control page (on a phone): what was shared holds no link
    crate::i18n::mark("No link to send"),
    // i18n: remote control page (on a phone): after "Ask for the quality next time"
    crate::i18n::mark("DDM will ask for the quality of the next video."),
    // i18n: remote control page (on a phone): a magnet link shared was added; DDM reads the torrent's files first
    crate::i18n::mark("DDM is reading the torrent: it joins the list in a moment."),
    // i18n: remote control page (on a phone): what was shared holds no address DDM downloads
    crate::i18n::mark("DDM found no link in what was shared."),
    // i18n: remote control page (on a phone): a link shared while DDM can't be reached (the phone away from home)
    crate::i18n::mark(
        "It goes to DDM as soon as this phone is on the same network as the computer.",
    ),
    // i18n: remote control page (on a phone): a link shared before this phone was paired
    crate::i18n::mark("Pair this phone with DDM first: the link goes once it is paired."),
    // i18n: remote control page (on a phone): a video quality: the best the site has
    crate::i18n::mark("Best quality"),
    // i18n: remote control page (on a phone): a video's sound only, as an MP3
    crate::i18n::mark("Audio (MP3)"),
    // i18n: remote control page (on a phone): a video's sound only, as the site has it (not converted)
    crate::i18n::mark("Audio (original)"),
    // i18n: remote control page (on a phone): the video's quality is chosen in DDM's Download video window on the computer
    crate::i18n::mark("Choose on the computer"),
    // i18n: remote control page (on a phone): button: save a file DDM sent to the phone
    crate::i18n::mark("Save"),
    // i18n: remote control page (on a phone): the address was copied
    crate::i18n::mark("Copied."),
    // i18n: remote control page (on a phone): a download's state: added, waiting to start
    crate::i18n::mark("Queued"),
    crate::i18n::mark("Downloading"),
    crate::i18n::mark("Stopped"),
    crate::i18n::mark("Complete"),
    crate::i18n::mark("Error"),
];

/// Texts the page shows that the app has already (the built-in categories' and queues' names).
const KNOWN: &[&str] = &[
    "General",
    "Compressed",
    "Documents",
    "Music",
    "Programs",
    "Video",
    "Torrents",
    "Main download queue",
    "Synchronization queue",
];

/// The units the page writes sizes and speeds with (context "unit"; key `unit:<template>`).
const UNITS: &[&str] = &["{n} KB", "{n} MB", "{n} GB", "{n} KB/sec", "{n} MB/sec"];

/// The page's texts in the first of `langs` (the browser's languages, most wanted first) that
/// DDM speaks; else in DDM's own language.
pub fn page_texts(langs: &str) -> mdm_remote::PageTexts {
    let i = crate::i18n::i18n();
    let lang = langs
        .split(',')
        .map(|t| t.split(';').next().unwrap_or("").trim())
        .filter(|t| !t.is_empty())
        .find_map(|t| i.match_tag(t))
        .unwrap_or_else(crate::i18n::lang);
    let mut texts = std::collections::BTreeMap::new();
    for s in PAGE.iter().chain(KNOWN) {
        texts.insert(on_page(s), on_page(i.t(lang, s)));
    }
    for u in UNITS {
        texts.insert(format!("unit:{u}"), i.tc(lang, "unit", u).to_owned());
    }
    mdm_remote::PageTexts {
        lang: i.code(lang).to_owned(),
        rtl: i.rtl(lang),
        texts,
    }
}

/// A text as the page shows it: the catalogs write an ampersand that is a name's own as "&&"
/// (a single one marks a menu's access key), and the page has no access keys.
fn on_page(text: &str) -> String {
    text.replace("&&", "&")
}

/// A QR code of `text` (black on white, whatever the theme: phones' cameras read it so) in the
/// middle of `rect`, with its quiet zone, in whole pixels.
pub fn paint_qr(p: &egui::Painter, rect: egui::Rect, text: &str) {
    use egui::{Color32, Rect, vec2};
    let Ok(qr) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else {
        return;
    };
    let n = qr.size();
    let quiet = 3;
    let cells = (n + 2 * quiet) as f32;
    let cell = (rect.width().min(rect.height()) / cells).floor().max(1.0);
    let side = cell * cells;
    let origin = (rect.center() - vec2(side / 2.0, side / 2.0)).round();
    p.rect_filled(
        Rect::from_min_size(origin, vec2(side, side)),
        0.0,
        Color32::WHITE,
    );
    for y in 0..n {
        for x in 0..n {
            if qr.get_module(x, y) {
                let at = origin + vec2((x + quiet) as f32 * cell, (y + quiet) as f32 * cell);
                p.rect_filled(
                    Rect::from_min_size(at, vec2(cell, cell)),
                    0.0,
                    Color32::BLACK,
                );
            }
        }
    }
}

/// A QR code of `text` for a terminal: two rows of modules per line, with half blocks. Light
/// modules are drawn (full blocks) and dark ones left as the terminal's background, so it reads
/// on a dark terminal, the usual one; its quiet zone is light.
pub fn qr_text(text: &str) -> String {
    let Ok(qr) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Low) else {
        return String::new();
    };
    let (n, quiet) = (qr.size(), 2);
    let dark = |x: i32, y: i32| x >= 0 && y >= 0 && x < n && y < n && qr.get_module(x, y);
    let mut out = String::new();
    let mut y = -quiet;
    while y < n + quiet {
        for x in -quiet..n + quiet {
            out.push(match (dark(x, y), dark(x, y + 1)) {
                (false, false) => '\u{2588}',
                (false, true) => '\u{2580}',
                (true, false) => '\u{2584}',
                (true, true) => ' ',
            });
        }
        out.push('\n');
        y += 2;
    }
    out
}

/// A torrent's files being looked up: filled in on the runtime when they are known; else why they
/// aren't, and whether nobody answered in time.
pub type Slot = Arc<Mutex<Option<Result<mdm_torrent::Meta, (String, bool)>>>>;

/// A torrent to add without its window (a paired device's, the watched folder's, one of several
/// given the same answer): its files looked up on the runtime, then added as Add torrent would
/// with everything chosen.
pub struct Lookup {
    pub slot: Slot,
    pub from_magnet: bool,
    pub how: How,
}

/// How a torrent is added without its window.
#[derive(Default)]
pub struct How {
    pub category: Option<Category>,
    /// The queue it waits in (by index), or None to start now.
    pub queue: Option<usize>,
    /// What Add torrent opens with when it can't be added without it; None: it isn't added then.
    pub ask: Option<Waiting>,
    /// The answer Add torrent was given for another: this one's too.
    pub like: Option<Like>,
    /// The id the paired device that sent it follows it by (`Command::post_look`).
    pub look: Option<String>,
}

/// A torrent waiting for Add torrent: a magnet link, an address or a .torrent's path, and how an
/// address is asked for.
pub type Waiting = (String, Option<crate::torrents::Remote>);

/// Add torrent's answer, for the other torrents that waited for it.
#[derive(Clone)]
pub struct Like {
    pub dir: std::path::PathBuf,
    pub start_now: bool,
    pub in_order: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every text the page shows is one the app translates for it.
    #[test]
    fn the_page_and_its_texts_agree() {
        let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../remote/web");
        let html = std::fs::read_to_string(web.join("index.html"))
            .unwrap()
            .replace("&amp;", "&");
        // Every script of the page, in its folder.
        let js: String = std::fs::read_dir(web.join("js"))
            .unwrap()
            .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
            .collect();
        let mut used = Vec::new();
        for attr in ["data-t=\"", "data-ta=\"", "data-tp=\""] {
            for part in html.split(attr).skip(1) {
                used.push(part.split('"').next().unwrap().to_owned());
            }
        }
        // T() and F() show a text; N() marks one shown later through T().
        for call in ["T('", "F('", "N('"] {
            for part in js.split(call).skip(1) {
                if part.starts_with('\'') {
                    continue;
                }
                used.push(part.split('\'').next().unwrap().to_owned());
            }
        }
        // The statuses, looked up by their English name.
        for s in mdm_ipc::api::STATUSES {
            used.push(s.to_owned());
        }
        assert!(used.len() > 40, "the page's texts were found");
        let listed = |u: &str| PAGE.iter().chain(KNOWN).any(|p| on_page(p) == u);
        for u in &used {
            assert!(
                listed(u),
                "the page shows {u:?}, which remote.rs doesn't list"
            );
        }
        for p in PAGE {
            assert!(
                used.iter().any(|u| *u == on_page(p)),
                "{p:?} is listed but not on the page"
            );
        }
    }

    #[test]
    fn texts_follow_the_browser() {
        let de = page_texts("de-DE,de;q=0.9,en;q=0.8");
        assert_eq!(de.lang, "de");
        assert!(!de.rtl);
        let ar = page_texts("ar-TN");
        assert_eq!(ar.lang, "ar");
        assert!(ar.rtl);
        assert_eq!(page_texts("en-US").texts["Pair"], "Pair");
        assert!(de.texts.contains_key("unit:{n} MB"));
    }

    /// Reach from anywhere can't be held to a network adapter: it stays off while one is chosen,
    /// connected or not, and the choice comes back with **Any**.
    #[test]
    fn reach_from_anywhere_is_off_while_an_adapter_is_chosen() {
        let on = |adapter: &str, anywhere: bool| {
            reach(&Settings {
                net_adapter: adapter.into(),
                remote_anywhere: anywhere,
                ..Settings::default()
            })
            .on
        };
        assert!(on("", true) && on("  ", true));
        assert!(!on("Lab adapter", true));
        assert!(!on("", false) && !on("Lab adapter", false));
    }

    /// Options → Remote → Files and reach → Relay server: a relay's address is the one reach
    /// from anywhere uses; empty, or anything else, iroh's public relays.
    #[test]
    fn the_relay_server_typed_is_the_one_used() {
        let own = |typed: &str| own_relay(typed).map(|u| u.to_string());
        assert_eq!(
            own(" https://relay.example.net/ ").as_deref(),
            Some("https://relay.example.net/")
        );
        assert!(own("http://192.168.1.20:3340").is_some());
        for public in ["", "  ", "relay.example.net", "ftp://relay.example.net/"] {
            assert_eq!(own(public), None, "{public:?}");
        }
        let relays = |typed: &str| {
            let s = Settings {
                remote_relay: typed.into(),
                ..Settings::default()
            };
            reach(&s).config.relays
        };
        // Test runs with MDM_REACH=loopback have no relay at all.
        if std::env::var_os("MDM_REACH").is_none() {
            assert!(matches!(
                relays("https://relay.example.net"),
                mdm_reach::Relays::Own(u) if u.host_str() == Some("relay.example.net")
            ));
            assert!(matches!(
                relays("relay.example.net"),
                mdm_reach::Relays::Public
            ));
            assert!(matches!(relays(""), mdm_reach::Relays::Public));
        }
    }
}
