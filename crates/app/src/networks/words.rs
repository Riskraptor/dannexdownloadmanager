//! The texts of the internet connections: their names, states, and what to say beside them. And
//! their colours.

use egui::Color32;

use super::{Every, Hint, Kind, Net, Off, Reach};
use crate::i18n::{fmt, t};

/// What a kind of network is called.
pub fn kind_name(k: Kind) -> &'static str {
    match k {
        // i18n: a kind of internet connection: the wireless one
        Kind::Wifi => t("Wi-Fi"),
        // i18n: a kind of internet connection: a network cable (Ethernet)
        Kind::Cable => t("Cable"),
        // i18n: a kind of internet connection: a phone plugged into the computer that shares its internet with it
        Kind::Phone => t("Phone"),
        // i18n: a kind of internet connection: the computer's own SIM card (4G, 5G)
        Kind::Mobile => t("Mobile data"),
        // i18n: a kind of network: a virtual private network
        Kind::Vpn => t("VPN"),
        // i18n: a kind of network: made by a program (a virtual machine), not a device
        Kind::Virtual => t("Virtual"),
    }
}

/// A network's name: the person's, else the system's, which says little of a phone ("Ethernet
/// 5") and nothing on Linux ("wlan0").
pub(super) fn name(kind: Kind, system: &str, called: &str) -> String {
    let called = called.trim();
    if !called.is_empty() {
        return called.to_owned();
    }
    let unclear = cfg!(target_os = "linux") || matches!(kind, Kind::Phone | Kind::Vpn);
    let said = kind_name(kind);
    let has = |what: &str| system.to_lowercase().contains(&what.to_lowercase());
    match () {
        () if system.is_empty() => said.to_owned(),
        () if unclear && !has(said) => format!("{said} ({system})"),
        () => system.to_owned(),
    }
}

/// Whether a network can be used, shortly (the list in Options).
pub fn reach_text(n: &Net) -> String {
    match n.reach {
        _ if n.spent() => fmt(
            // i18n: an internet connection's state: the data limit set for it is used up; {date} is the day it counts from zero again
            t("Data limit reached until {date}"),
            &[("date", &crate::regional::month_day(n.again))],
        ),
        Reach::Ready if n.doubt => {
            // i18n: an internet connection's state: connected, but the system says there is no internet on it
            t("Connected, no internet seen").to_owned()
        }
        // i18n: an internet connection's state
        Reach::Ready => t("Connected").to_owned(),
        // i18n: an internet connection's state: plugged in or joined, but it leads nowhere
        Reach::NoInternet => t("No internet").to_owned(),
        // i18n: an internet connection's state: the system sends DDM's connections another way
        Reach::NotHeld => t("Can't be chosen").to_owned(),
        // i18n: an internet connection's state: unplugged, switched off, out of reach
        Reach::Gone => t("Not connected").to_owned(),
    }
}

/// How a network does in one download (the progress window).
pub fn state_text(v: &mdm_engine::NetworkView) -> String {
    use mdm_engine::NetworkState as S;
    match &v.state {
        S::Active if v.receiving > 0 => crate::i18n::tn(
            u64::from(v.receiving),
            // i18n: an internet connection in a download's progress window: {n} = how many connections bring the file over it
            "Downloading, {n} connection",
            "Downloading, {n} connections",
        ),
        // i18n: an internet connection in a download's progress window: it is being connected, or waits for a part to bring
        S::Active => t("Ready").to_owned(),
        // i18n: an internet connection in a download's progress window: nothing comes from the server over it; DDM tries again by itself
        S::Unreachable => t("Can't reach the server, trying again").to_owned(),
        S::Refused(_) => {
            // i18n: an internet connection in a download's progress window: the server turns it away; DDM tries again by itself
            t("Turned away by the server, trying again").to_owned()
        }
        S::Offline => t("Not connected").to_owned(),
        // i18n: an internet connection in a download's progress window: the data limit set for it is used up
        S::LimitReached => t("Data limit reached").to_owned(),
        // i18n: an internet connection in a download's progress window: switched off for this download
        S::Off => t("Off").to_owned(),
    }
}

/// What the status bar and the tray say (`said`: "2 downloading, 1.25 MB/sec"), over `n`
/// networks.
pub fn over_text(said: &str, n: usize) -> String {
    fmt(
        &crate::i18n::tn(
            n as u64,
            // i18n: status bar and tray tooltip: {said} is "2 downloading, 1.25 MB/sec", {n} over how many internet connections (Wi-Fi, a cable, a phone) at once
            "{said}, {n} network",
            "{said}, {n} networks",
        ),
        &[("said", said)],
    )
}

/// Why downloads go over one connection, the usual way.
pub fn off_text(o: &Off) -> String {
    match o {
        Off::Switch => {
            // i18n: Options → Connection → Internet connections, while the feature is off
            t("Off: downloads use the computer's main connection.").to_owned()
        }
        Off::Adapter(name) => fmt(
            // i18n: why several internet connections aren't used together; {name} is the adapter chosen in Options → Proxy / Socks → Network adapter
            t(
                "Not used: every connection is held to {name} (Options, Proxy / Socks, Network adapter).",
            ),
            &[("name", name)],
        ),
        Off::Vpn(name) => fmt(
            // i18n: why several internet connections aren't used together; {name} is the VPN's
            t(
                "Not used while {name} carries this computer's internet: downloads stay inside the VPN.",
            ),
            &[("name", name)],
        ),
        Off::NoneOn => {
            // i18n: why several internet connections aren't used together: none of the list is ticked
            t("Not used: no connection is ticked.").to_owned()
        }
    }
}

/// What is worth knowing beside the list.
pub fn hint_text(h: &Hint) -> String {
    match h {
        Hint::SameRouter(a, b) => fmt(
            // i18n: advice beside the list of internet connections; {a} and {b} are two of them (Wi-Fi, Ethernet)
            t(
                "{a} and {b} go through the same router: they share its line, so together they are hardly faster than one.",
            ),
            &[("a", a), ("b", b)],
        ),
        Hint::Policy => {
            // i18n: advice beside the list of internet connections. The quoted name is a Windows group policy's
            t(
                "A Windows policy switches Wi-Fi off while a cable is in (\"Minimize the number of simultaneous connections to the Internet or a Windows Domain\"). Whoever manages this computer can change it.",
            )
            .to_owned()
        }
        Hint::NotHeld(name) => fmt(
            // i18n: advice beside the list of internet connections: {name} is one the system doesn't let DDM choose
            t(
                "This computer doesn't let DDM send downloads over {name}: only the main connection would really be used.",
            ),
            &[("name", name)],
        ),
        Hint::OnlyOne(name) => fmt(
            // i18n: advice beside the list of internet connections: only {name} is connected and ticked
            t(
                "Only {name} can be used now. Connect another one to add its speed; Wi-Fi often has to be joined by hand while a cable is in.",
            ),
            &[("name", name)],
        ),
    }
}

/// A data allowance's period.
pub fn every_text(e: Every) -> &'static str {
    match e {
        // i18n: how often a data limit starts again: 5 GB "a day"
        Every::Day => t("a day"),
        // i18n: how often a data limit starts again: 5 GB "a week"
        Every::Week => t("a week"),
        // i18n: how often a data limit starts again: 5 GB "a month"
        Every::Month => t("a month"),
    }
}

/// Colour `i` of the networks' (`COLOURS`), told apart by people who see red and green alike
/// too: they differ in lightness, and each row also says its name.
pub fn colour(i: u8, dark: bool) -> Color32 {
    // Blue, green, orange, purple, teal, rose, olive, slate.
    const LIGHT: [u32; 8] = [
        0x2F6FD6, 0x2E9E4F, 0xE08A1E, 0x8A4FC7, 0x1393A0, 0xCF4A74, 0x8A8B1F, 0x5F6F82,
    ];
    const DARK: [u32; 8] = [
        0x5B94F0, 0x4CBF70, 0xF0A544, 0xAD7BE6, 0x35B8C6, 0xEA7398, 0xB3B445, 0x8C9DB2,
    ];
    let all = if dark { &DARK } else { &LIGHT };
    let [_, r, g, b] = all[usize::from(i) % all.len()].to_be_bytes();
    Color32::from_rgb(r, g, b)
}
