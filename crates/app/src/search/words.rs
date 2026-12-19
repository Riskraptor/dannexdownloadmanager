//! The Search's words, each through `crate::i18n`: the kinds, the filters' choices, the status
//! line, how long ago, a swarm's size.

use mdm_search::Kind;

use super::service::{Pause, State};

pub fn kind(k: Kind) -> &'static str {
    match k {
        // i18n: Search: a torrent's type (mostly video files); also a choice of the Type filter
        Kind::Video => crate::i18n::t("Video"),
        // i18n: Search: a torrent's type (mostly music or other sound); also a choice of the Type filter
        Kind::Audio => crate::i18n::t("Audio"),
        // i18n: Search: a torrent's type (programs, games, disk images); also a choice of the Type filter
        Kind::Software => crate::i18n::t("Software"),
        // i18n: Search: a torrent's type (books, papers, comics, documents); also a choice of the Type filter
        Kind::Document => crate::i18n::t("Books and documents"),
        // i18n: Search: a torrent's type (pictures); also a choice of the Type filter
        Kind::Image => crate::i18n::t("Pictures"),
        // i18n: Search: a torrent's type (zip, rar, 7z files); also a choice of the Type filter
        Kind::Archive => crate::i18n::t("Archives"),
        // i18n: Search: a torrent's type (none of the others); also a choice of the Type filter
        Kind::Other => crate::i18n::t("Other"),
    }
}

/// The search box's hint while it is empty.
pub fn hint() -> &'static str {
    // i18n: Search: the grey hint in the empty search box (a name, words, or a magnet link)
    crate::i18n::t("Search torrents by name, or paste a magnet link")
}

/// The status line: what the crawl is doing.
pub fn state(s: State) -> &'static str {
    match s {
        // i18n: Search: status line: the background look at the DHT is off
        State::Off => crate::i18n::t("Looking for torrents is off"),
        // i18n: Search: status line: DDM is finding its first DHT nodes
        State::Starting => crate::i18n::t("Joining the DHT..."),
        // i18n: Search: status line: DDM is looking at the DHT for torrents in the background
        State::Crawling => crate::i18n::t("Looking for torrents on the DHT"),
        // i18n: Search: status line: the look at the DHT waits because the connection is metered (counted or charged data)
        State::Waiting(Pause::Metered) => crate::i18n::t("Waiting: the connection is metered"),
        // i18n: Search: status line: the look at the DHT waits because the data plan's cap is reached (Scheduler → Data plan)
        State::Waiting(Pause::DataPlan) => {
            crate::i18n::t("Waiting: the data plan's cap is reached")
        }
        // i18n: Search: status line: the look at the DHT waits while downloads run (so they have the connection)
        State::Waiting(Pause::Downloads) => crate::i18n::t("Waiting while downloads run"),
        // i18n: Search: status line: the look at the DHT waits because the network adapter chosen in Options (a VPN's, usually), or every network, isn't connected
        State::Waiting(Pause::Network) => {
            crate::i18n::t("Waiting: the network DDM uses isn't connected")
        }
        // i18n: Search: status line: no DHT node answers (no internet, or UDP blocked by a firewall or the network)
        State::NoNetwork => {
            crate::i18n::t("No DHT node answers: no internet, or a firewall blocks UDP")
        }
    }
}

/// "12,345 torrents".
pub fn torrents(n: u64) -> String {
    crate::i18n::tn(
        n,
        // i18n: Search: how many torrents the index on this computer holds; {n} a number
        "{n} torrent",
        "{n} torrents",
    )
}

/// "640 an hour".
pub fn per_hour(n: f64) -> String {
    let n = n.round() as u64;
    crate::i18n::tn(
        n,
        // i18n: Search: status line: how many torrents were found per hour lately; {n} a number
        "{n} found an hour",
        "{n} found an hour",
    )
}

/// "58 results", or "500 of 2,341 results".
pub fn results(shown: usize, total: usize) -> String {
    if shown < total {
        crate::i18n::fmt(
            // i18n: Search: how many results show of all that matched; {shown} and {total} numbers
            crate::i18n::t("{shown} of {total} results"),
            &[
                ("shown", &crate::i18n::count(shown as u64)),
                ("total", &crate::i18n::count(total as u64)),
            ],
        )
    } else {
        crate::i18n::tn(
            total as u64,
            // i18n: Search: how many results matched; {n} a number
            "{n} result",
            "{n} results",
        )
    }
}

/// How long ago `then` (Unix seconds) was, roughly: "just now", "5 min ago", "3 hours ago",
/// "2 days ago", or the date.
pub fn ago(then: i64, now: i64) -> String {
    let secs = (now - then).max(0);
    if secs < 60 {
        // i18n: Search: when a torrent was found or checked: less than a minute ago
        return crate::i18n::t("just now").to_owned();
    }
    if secs < 3600 {
        let m = secs / 60;
        return crate::i18n::tn(
            m as u64,
            // i18n: Search: when a torrent was found or checked; {n} minutes
            "{n} min ago",
            "{n} min ago",
        );
    }
    if secs < 86_400 {
        let h = secs / 3600;
        return crate::i18n::tn(
            h as u64,
            // i18n: Search: when a torrent was found or checked; {n} hours
            "{n} hour ago",
            "{n} hours ago",
        );
    }
    if secs < 30 * 86_400 {
        let d = secs / 86_400;
        return crate::i18n::tn(
            d as u64,
            // i18n: Search: when a torrent was found or checked; {n} days
            "{n} day ago",
            "{n} days ago",
        );
    }
    chrono::DateTime::from_timestamp(then, 0)
        .map(|t| crate::regional::short_date(t.with_timezone(&chrono::Local).date_naive()))
        .unwrap_or_default()
}

/// A swarm as last checked: "12 seeds, 40 peers"; None when it never was.
pub fn swarm(seeds: Option<u32>, leechers: Option<u32>) -> Option<String> {
    let (s, l) = (seeds?, leechers.unwrap_or(0));
    Some(crate::i18n::fmt(
        // i18n: Search: a torrent's swarm as the DHT estimates it: {seeds} computers with all of it, {peers} still downloading it
        crate::i18n::t("{seeds} seeds, {peers} peers"),
        &[
            ("seeds", &crate::i18n::count(s.into())),
            ("peers", &crate::i18n::count(l.into())),
        ],
    ))
}

/// Where a release's picture comes from (`release::Release::source`), in the person's words.
pub fn release_source(s: &str) -> &'static str {
    match s {
        // i18n: Search: a tag in the details pane: the torrent was made from a Blu-ray disc
        "Blu-ray" => crate::i18n::t("Blu-ray"),
        // i18n: Search: a tag in the details pane: the torrent was made from a streaming service on the web
        "Web" => crate::i18n::t("Web"),
        // i18n: Search: a tag in the details pane: the torrent was recorded from television
        "TV" => crate::i18n::t("TV recording"),
        // i18n: Search: a tag in the details pane: the torrent was made from a DVD
        "DVD" => crate::i18n::t("DVD"),
        _ => crate::i18n::t("Other"),
    }
}

/// A language a release's name says it has (`release::Release::languages`).
pub fn release_language(l: &str) -> &'static str {
    match l {
        // i18n: Search: a tag in the details pane: the torrent has several languages
        "Multi" => crate::i18n::t("Several languages"),
        // i18n: Search: a tag in the details pane: the torrent has two soundtracks in two languages
        "Dual audio" => crate::i18n::t("Two languages"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "French" => crate::i18n::t("French"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "German" => crate::i18n::t("German"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Spanish" => crate::i18n::t("Spanish"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Italian" => crate::i18n::t("Italian"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Russian" => crate::i18n::t("Russian"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Portuguese" => crate::i18n::t("Portuguese"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Hindi" => crate::i18n::t("Hindi"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Japanese" => crate::i18n::t("Japanese"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Korean" => crate::i18n::t("Korean"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Chinese" => crate::i18n::t("Chinese"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Arabic" => crate::i18n::t("Arabic"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Turkish" => crate::i18n::t("Turkish"),
        // i18n: Search: a tag in the details pane: a language the torrent's name says it has
        "Polish" => crate::i18n::t("Polish"),
        _ => crate::i18n::t("Other"),
    }
}

/// What the look for torrents uses of the connection now, of what it may: "Using 24 KB/s of
/// 1.0 MB/s", or "... of 4.0 MB/s while the line is idle" when its share grew. (The status
/// line showed the speed alone, which read as a download's.)
pub fn traffic(rate: f64, now: u64, set: u64) -> String {
    // Short ("24 KB/s"), not the progress window's three decimals: a status line's figure.
    let (rate, share) = (
        crate::model::rate_short(rate),
        crate::model::rate_short(now as f64),
    );
    let args = [("rate", rate.as_str()), ("share", share.as_str())];
    if now > set {
        crate::i18n::fmt(
            // i18n: Search: what the look for torrents uses of the connection now ({rate} "24 KB/s") of its share, grown while no download runs ({share} "4.0 MB/s")
            crate::i18n::t("Using {rate} of {share} while the line is idle"),
            &args,
        )
    } else {
        crate::i18n::fmt(
            // i18n: Search: what the look for torrents uses of the connection now ({rate} "24 KB/s") of the share set in its settings ({share} "1.0 MB/s")
            crate::i18n::t("Using {rate} of {share}"),
            &args,
        )
    }
}

/// What the look for torrents found and uses: "18,142 torrents · 1,240 found an hour · Using
/// 75 KB/s of 1.0 MB/s" (the parts it has).
pub fn found(sh: &super::service::Shared) -> String {
    let mut parts = vec![torrents(sh.totals.torrents)];
    if sh.state == State::Crawling {
        if sh.per_hour >= 1.0 {
            parts.push(per_hour(sh.per_hour));
        }
        if sh.rate_now > 0 {
            parts.push(traffic(sh.rate, sh.rate_now, sh.set_rate));
        }
    }
    parts.join(" \u{00b7} ")
}
