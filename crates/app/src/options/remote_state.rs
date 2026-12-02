//! Options → Remote's words for each paired device's state: how it is connected now (the cable,
//! the adapter it is reached over), or why not, with the fix; and what Windows Defender Firewall
//! does to DDM on this computer (crate::firewall), when it keeps other devices out.

use std::time::{Duration, Instant};

/// A phone or computer whose page or app asked within this long is connected.
const PHONE_NOW: i64 = 120;

/// The adapter `ip` is reached over, or None (this computer itself, an address no network of
/// this computer's holds).
fn adapter(ip: Option<std::net::IpAddr>) -> Option<String> {
    ip.filter(|i| !i.is_loopback())
        .and_then(crate::lan::adapter_of)
}

/// "Online (Wi-Fi)", "Online (cable)", or "Online".
fn online(cable: bool, ip: Option<std::net::IpAddr>) -> String {
    if cable {
        // i18n: Options → Remote → Paired devices, Last seen column: a paired DDM is reached now over a network cable straight between the two computers (short)
        return crate::i18n::t("Online (cable)").to_owned();
    }
    match adapter(ip) {
        Some(a) => crate::i18n::fmt(
            // i18n: Options → Remote → Paired devices, Last seen column: reached now over this network adapter; {adapter} = its name as Windows shows it ("Wi-Fi", "Ethernet") (short)
            crate::i18n::t("Online ({adapter})"),
            &[("adapter", &crate::i18n::isolate(&a))],
        ),
        // i18n: Options → Remote → Paired devices, Last seen column: a paired DDM is on the network now
        None => crate::i18n::t("Online").to_owned(),
    }
}

/// A paired DDM's Last seen column: how it is reached now, or why not in a word (`seen`: its
/// last time, for one simply not found).
pub(super) fn peer_column(p: &mdm_lan::PeerView, seen: impl Fn(i64) -> String) -> String {
    use mdm_lan::Problem;
    if let Some(n) = p.clock_off {
        return crate::i18n::fmt(
            // i18n: Options → Remote → Paired devices, Last seen column: a paired DDM's computer clock is {n} minutes off this one's, too far for it to be found on the network (short)
            crate::i18n::t("Clock off by {n} min"),
            &[("n", &n.to_string())],
        );
    }
    if p.online {
        return online(p.link == Some(mdm_lan::Link::Cable), p.addr.map(|a| a.ip()));
    }
    match p.problem {
        // i18n: Options → Remote → Paired devices, Last seen column: a paired DDM was found on the network but its connection is refused (a firewall) (short)
        Some(Problem::NoAnswer(_)) => crate::i18n::t("Not answering").to_owned(),
        // i18n: Options → Remote → Paired devices, Last seen column: the other DDM removed this one from its paired devices (short)
        Some(Problem::Unpaired) => crate::i18n::t("Unpaired there").to_owned(),
        // i18n: Options → Remote → Paired devices, Last seen column: the pairing's key is in the system's keychain, which is locked now (short)
        Some(Problem::NoKey) => crate::i18n::t("Key locked").to_owned(),
        _ => seen(p.seen),
    }
}

/// A paired DDM's state in a sentence, with the fix (under the list, while it is selected).
pub(super) fn peer_detail(p: &mdm_lan::PeerView) -> String {
    use mdm_lan::Problem;
    let who = crate::i18n::isolate(&p.name);
    let at = p
        .addr
        .map(|a| crate::i18n::ltr(&a.ip().to_string()))
        .unwrap_or_default();
    if p.online {
        let how = if p.link == Some(mdm_lan::Link::Cable) {
            // i18n: Options → Remote, under the paired devices: how the selected DDM is reached; {device} = its computer's name, {address} = its address
            crate::i18n::t(
                "{device} is reached over the cable ({address}): LAN Boost uses it first.",
            )
        } else {
            // i18n: Options → Remote, under the paired devices: the selected DDM is reached on the network; {device} = its computer's name, {address} = its address
            crate::i18n::t("{device} is reached on the network ({address}).")
        };
        return crate::i18n::fmt(how, &[("device", &who), ("address", &at)]);
    }
    let text = match p.problem {
        // i18n: Options → Remote, under the paired devices: the selected DDM was heard at {address} but refuses DDM's connection; the fix is on that computer; "Windows Defender Firewall" and the network kinds as Windows names them
        Some(Problem::NoAnswer(_)) => crate::i18n::t(
            "{device} is on the network ({address}) but doesn't answer: on {device}, let Dannex Download Manager through Windows Defender Firewall on private networks (public ones too, for a cable straight between the computers). A router's guest network keeps devices apart too.",
        ),
        // i18n: Options → Remote, under the paired devices: the other DDM removed this one; {device} = its computer's name; "Remove" and "Pair with DDM..." are this page's buttons
        Some(Problem::Unpaired) => crate::i18n::t(
            "{device} no longer knows this DDM: Remove it here, then pair the two again with Pair with DDM....",
        ),
        // i18n: Options → Remote, under the paired devices: the pairing's key is in the system's keychain, which can't be read now; {device} = the DDM's computer's name
        Some(Problem::NoKey) => crate::i18n::t(
            "The key paired with {device} is in the system's keychain, which can't be read now (locked).",
        ),
        // i18n: Options → Remote, under the paired devices: the selected DDM isn't found on any network this computer is on; {device} = its computer's name
        _ => crate::i18n::t(
            "{device} isn't on a network this computer is on now: it may be off, asleep or away. DDM finds it again as soon as it is.",
        ),
    };
    crate::i18n::fmt(text, &[("device", &who), ("address", &at)])
}

/// A phone's or computer's Last seen column: online while it asked lately (its adapter), else
/// when it last did.
pub(super) fn device_column(d: &mdm_remote::Device, seen: impl Fn(i64) -> String) -> String {
    if mdm_remote::devices::now() - d.seen < PHONE_NOW {
        online(false, d.addr)
    } else {
        seen(d.seen)
    }
}

/// What Windows Defender Firewall does to DDM here, when it keeps other devices out on some
/// kind of network, and the fix (looked up at most every 15 s: Options draws at every frame).
pub(super) fn firewall_warning() -> Option<&'static str> {
    use crate::firewall::Profile;
    type Seen = Option<(Instant, Option<crate::firewall::Firewall>)>;
    static SEEN: std::sync::Mutex<Seen> = std::sync::Mutex::new(None);
    let mut seen = SEEN.lock().unwrap();
    if seen
        .as_ref()
        .is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(15))
    {
        *seen = Some((Instant::now(), crate::firewall::now()));
    }
    let f = seen.as_ref()?.1?;
    let text = match (f.keeps_out(Profile::Private), f.keeps_out(Profile::Public)) {
        (true, true) => crate::i18n::t(
            // i18n: Options → Remote, at the bottom: Windows Defender Firewall blocks DDM on every kind of network; the fix; use the names Windows shows in the language
            "Windows Defender Firewall keeps phones and computers from reaching DDM. To let them: Windows Security, Firewall & network protection, Allow an app through firewall, Dannex Download Manager: tick Private (and Public for a cable straight to another computer).",
        ),
        (true, false) => crate::i18n::t(
            // i18n: Options → Remote, at the bottom: Windows Defender Firewall blocks DDM on private (home) networks; the fix; use the names Windows shows in the language
            "Windows Defender Firewall keeps phones and computers on private networks from reaching DDM. To let them: Windows Security, Firewall & network protection, Allow an app through firewall, Dannex Download Manager: tick Private.",
        ),
        (false, true) => crate::i18n::t(
            // i18n: Options → Remote, at the bottom: Windows Defender Firewall blocks DDM on public networks, which a cable straight between two computers is; the fix; use the names Windows shows in the language
            "Windows Defender Firewall keeps DDM closed on public networks: a cable straight to another computer is one. To use it: Windows Security, Firewall & network protection, Allow an app through firewall, Dannex Download Manager: tick Public.",
        ),
        (false, false) => return None,
    };
    Some(text)
}
