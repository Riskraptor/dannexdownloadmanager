//! "Why doesn't it connect?" in words: a cause's few words, its sentence, and what was asked.

use super::look::Asked;
use super::{Cause, Proxied};
use crate::i18n::{fmt, isolate, ltr, t};

/// The cause in a few words.
pub fn title(c: &Cause) -> String {
    let text = match c {
        // i18n: "Why doesn't it connect?" headline: the network adapter chosen in Options is off or unplugged
        Cause::Adapter(_) => t("The chosen network is off"),
        // i18n: "Why doesn't it connect?" headline: no cable, no Wi-Fi
        Cause::NoNetwork => t("This computer has no network"),
        // i18n: "Why doesn't it connect?" headline: a hotel's or a train's Wi-Fi, which shows a page first
        Cause::SignIn => t("This network wants a sign-in first"),
        // i18n: "Why doesn't it connect?" headline: a rule of Windows Defender Firewall
        Cause::Firewall => t("The firewall blocks DDM"),
        // i18n: "Why doesn't it connect?" headline: a firewall or an antivirus stops DDM alone
        Cause::Stopped => t("Something on this computer blocks DDM"),
        Cause::Proxy(_, why) => match why {
            // i18n: "Why doesn't it connect?" headline
            Proxied::Silent => t("Your proxy doesn't answer"),
            // i18n: "Why doesn't it connect?" headline
            Proxied::Login => t("Your proxy asks for a login"),
            // i18n: "Why doesn't it connect?" headline: the proxy itself has no internet
            Proxied::NoWayOut => t("Your proxy reaches nothing"),
        },
        // i18n: "Why doesn't it connect?" headline
        Cause::Dns => t("The DNS server finds no address"),
        // i18n: "Why doesn't it connect?" headline
        Cause::Vpn(_) => t("Your VPN may be what stops it"),
        // i18n: "Why doesn't it connect?" headline: the router answers, the internet behind it doesn't
        Cause::NoInternet => t("There is no internet"),
        // i18n: "Why doesn't it connect?" headline: no server has the name in the download's address
        Cause::NoSuchName(_) => t("Nobody knows this server"),
        // i18n: "Why doesn't it connect?" headline
        Cause::Clock(_) => t("This computer's clock is wrong"),
        // i18n: "Why doesn't it connect?" headline: an antivirus or a company's network reads secure connections
        Cause::Opened(_) => t("Secure connections are looked into here"),
        // i18n: "Why doesn't it connect?" headline
        Cause::Certificate(..) => t("The server's certificate is refused"),
        // i18n: "Why doesn't it connect?" headline
        Cause::Server { refused: true, .. } => t("The server turns connections away"),
        // i18n: "Why doesn't it connect?" headline
        Cause::Server { .. } => t("The server doesn't answer"),
        // i18n: "Why doesn't it connect?" headline
        Cause::Answers(_) => t("The server answers now"),
    };
    text.to_owned()
}

/// The cause in a sentence or two, with what to do where DDM can't.
pub fn sentence(c: &Cause) -> String {
    match c {
        Cause::Adapter(name) => fmt(
            // i18n: "Why doesn't it connect?"; {name} the network adapter's name (Ethernet, a VPN's)
            t(
                "Options keep DDM to {name}, which isn't connected. Connect it, or choose another in Options.",
            ),
            &[("name", &isolate(name))],
        ),
        // i18n: "Why doesn't it connect?" without any network
        Cause::NoNetwork => {
            t("Plug the cable in, or connect to a Wi-Fi. The download goes on by itself then.")
                .to_owned()
        }
        // i18n: "Why doesn't it connect?" on a network with a sign-in page (a hotel's Wi-Fi)
        Cause::SignIn => t(
            "It answers every address with a page of its own, as hotels and trains do. Open that page, sign in, then try again.",
        )
        .to_owned(),
        // i18n: "Why doesn't it connect?": a rule of Windows Defender Firewall keeps DDM from the internet
        Cause::Firewall => t(
            "Windows' firewall has an outbound rule that keeps DDM from the internet. Turn that rule off under Outbound Rules.",
        )
        .to_owned(),
        // i18n: "Why doesn't it connect?": a firewall or an antivirus other than Windows' own, whose name DDM can't tell
        Cause::Stopped => t(
            "The internet is there, but DDM's connections are stopped before they leave. Look in your antivirus or firewall program for DDM, and allow it.",
        )
        .to_owned(),
        Cause::Proxy(at, why) => fmt(
            match why {
                // i18n: "Why doesn't it connect?"; {proxy} the proxy's address (10.0.0.1:3128)
                Proxied::Silent => t(
                    "Everything goes through {proxy}, and nothing answers there. Check its address, or choose No proxy.",
                ),
                // i18n: "Why doesn't it connect?"; {proxy} the proxy's address (10.0.0.1:3128)
                Proxied::Login => t(
                    "{proxy} lets nobody through without a user name and a password, and refused DDM's.",
                ),
                // i18n: "Why doesn't it connect?"; {proxy} the proxy's address (10.0.0.1:3128)
                Proxied::NoWayOut => t(
                    "{proxy} answers, but reaches neither this server nor any other. Try another proxy, or none.",
                ),
            },
            &[("proxy", &ltr(at))],
        ),
        // i18n: "Why doesn't it connect?": looking names up fails while the internet is there
        Cause::Dns => t(
            "The internet is there, but the server that turns names into addresses doesn't help. Another one, chosen in DNS settings, may.",
        )
        .to_owned(),
        Cause::Vpn(name) => fmt(
            // i18n: "Why doesn't it connect?"; {name} the VPN's network adapter
            t(
                "Everything goes through {name}, and nothing comes back. Connect the VPN again, or turn it off and try without it.",
            ),
            &[("name", &isolate(name))],
        ),
        // i18n: "Why doesn't it connect?": connected to a router, and no internet behind it
        Cause::NoInternet => t(
            "This computer is on a network, but no site answers. Restarting the router often helps. The download goes on by itself once the internet is back.",
        )
        .to_owned(),
        Cause::NoSuchName(host) => fmt(
            // i18n: "Why doesn't it connect?"; {server} the server's name (files.example.com)
            t(
                "The DNS server says {server} doesn't exist. The address may be mistyped or the site gone; some DNS servers also hide sites.",
            ),
            &[("server", &ltr(host))],
        ),
        Cause::Clock(_) => fmt(
            // i18n: "Why doesn't it connect?"; {time} the date and time this computer shows (1/5/2021 10:32)
            t(
                "It says {time}, so good certificates look out of date. Set the clock, then try again.",
            ),
            &[(
                "time",
                &crate::regional::short_date_time(crate::clock::now().naive_local()),
            )],
        ),
        Cause::Opened(by) => fmt(
            // i18n: "Why doesn't it connect?"; {issuer} the name on the certificate (an antivirus', a company's)
            t(
                "Every site shows a certificate by {issuer}, which this computer doesn't know: an antivirus or your network opens secure connections. Turn that off for DDM there, or ask whoever runs the network.",
            ),
            &[("issuer", &isolate(by))],
        ),
        Cause::Certificate(host, fault) => {
            let what = crate::errors::certificate(host, fault);
            // i18n: "Why doesn't it connect?": after the sentence that says what is wrong with the server's certificate
            let then = t("DDM doesn't download from a server it can't be sure of.");
            format!("{what}. {then}")
        }
        Cause::Server { host, refused } => fmt(
            match refused {
                // i18n: "Why doesn't it connect?"; {server} the server's name
                true => t(
                    "Your internet works, and {server} refused the connection. It may be down for a while; try later.",
                ),
                // i18n: "Why doesn't it connect?"; {server} the server's name
                false => t(
                    "Your internet works, but nothing comes back from {server}. It may be down, or not reachable from where you are; try later.",
                ),
            },
            &[("server", &ltr(host))],
        ),
        Cause::Answers(host) => fmt(
            // i18n: "Why doesn't it connect?" when the server answers again; {server} its name
            t("{server} answers this computer. Start the download again."),
            &[("server", &ltr(host))],
        ),
    }
}

/// What was asked, small under the rest: so nobody wonders where it looked.
pub fn evidence(a: &Asked) -> String {
    fmt(
        // i18n: "Why doesn't it connect?", small at the bottom: what DDM asked; {server} the download's server, {site} the system's own test site
        t("Asked: {server}, {site}"),
        &[("server", &ltr(&a.server)), ("site", &ltr(&a.site))],
    )
}
