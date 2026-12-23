//! The "Why is it slow?" window: a few seconds' measuring (the quick sample, the disk's share),
//! then the main finding in a line, a sentence on it, the fix as one button where there is one,
//! the other findings under it, and what was measured, small. For a download that doesn't
//! connect it looks for the cause of that instead (`connect`), under its own title.

use std::time::{Duration, Instant};

use egui::vec2;

use super::connect::certificate::CertAsk;
use super::connect::{self, Cause, look, words};
use super::diagnose::{Facts, Finding, Fix, Sample, SystemPage, diagnose};
use super::sample::{Found, READS, Running};
use crate::dialogs::{Outcome, grow_extra, grow_px, window};
use crate::winui::{self, ButtonKind, r};

const W: f32 = 460.0;
const KEY: &str = "why-slow";

/// What the window asks of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyAction {
    None,
    Close,
    /// Measure again (the app starts a new sample).
    Again,
    Fix(Fix),
}

/// What was found: of a slow download, or of one that doesn't connect.
enum Told {
    Slow(Finding),
    Shut(Cause),
}

impl Told {
    fn title(&self) -> String {
        match self {
            Told::Slow(f) => title(*f),
            Told::Shut(c) => words::title(c),
        }
    }

    fn sentence(&self, facts: &Facts) -> String {
        match self {
            Told::Slow(f) => sentence(*f, facts),
            Told::Shut(c) => words::sentence(c),
        }
    }
}

pub struct WhyWindow {
    pub id: u64,
    name: String,
    opened: Instant,
    sample: Option<Running>,
    /// The download's speed as the sample started, and its bytes over time since.
    before: f64,
    bytes: Vec<(Instant, u64)>,
    /// Its connections' disk wait over time since.
    disk: Vec<(Instant, Duration, usize)>,
    /// The look for what keeps it from connecting, in the measuring's place.
    look: Option<look::Running>,
    seen: Option<connect::Seen>,
    /// The findings, once measured.
    found: Option<Vec<(Told, Option<Fix>)>>,
    facts: Facts,
}

impl WhyWindow {
    /// For download `id` (`name`), its speed `before` now; `sample` running when one could start.
    pub fn new(id: u64, name: String, before: f64, sample: Option<Running>) -> Self {
        WhyWindow {
            id,
            name,
            opened: Instant::now(),
            sample,
            before,
            bytes: Vec::new(),
            disk: Vec::new(),
            look: None,
            seen: None,
            found: None,
            facts: Facts::default(),
        }
    }

    /// For download `id` (`name`), which doesn't connect: `look` says why once it ends.
    pub fn unconnected(id: u64, name: String, look: look::Running) -> Self {
        WhyWindow {
            look: Some(look),
            ..WhyWindow::new(id, name, 0.0, None)
        }
    }

    /// The certificate its server showed, to ask the person about (`Fix::Certificate`).
    pub fn certificate(&self) -> Option<CertAsk> {
        let seen = self.seen.as_ref()?;
        let (fault, shown) = (seen.fault.clone()?, seen.certificate.clone()?);
        Some(CertAsk::new(self.id, seen.host.clone(), fault, shown))
    }

    /// What the look found, once it ended.
    pub fn looked(&mut self) {
        let Some(look) = self.look.as_ref().filter(|_| self.found.is_none()) else {
            return;
        };
        if let Some(seen) = look.seen.lock().unwrap().take() {
            tracing::info!("why it doesn't connect: {seen:?}");
            let told = connect::causes(&seen).into_iter();
            self.found = Some(told.map(|(c, fix)| (Told::Shut(c), fix)).collect());
            self.seen = Some(seen);
        }
    }

    /// The facts as the app sees them this frame, its bytes so far and its connections' disk
    /// wait (with how many receive).
    pub fn observe(&mut self, facts: Facts, downloaded: u64, disk: Option<(Duration, usize)>) {
        let now = Instant::now();
        self.bytes.push((now, downloaded));
        if let Some((d, n)) = disk {
            self.disk.push((now, d, n));
        }
        if self.found.is_some() || self.look.is_some() {
            return;
        }
        self.facts = facts;
        let measured_long_enough = self.opened.elapsed() >= READS;
        let found = self.sample.as_ref().map(|s| *s.found.lock().unwrap());
        let done = match &found {
            None => measured_long_enough,
            Some(f) => f.is_some() && measured_long_enough,
        };
        if !done && self.opened.elapsed() < Duration::from_secs(10) {
            return;
        }
        let mut facts = self.facts.clone();
        facts.disk_share = self.disk_share();
        facts.sample = found.flatten().and_then(|f| self.sample_of(f));
        self.found = Some(slow(&facts));
        self.facts = facts;
    }

    /// The sample's finding beside the download's own speed over the same seconds.
    fn sample_of(&self, f: Found) -> Option<Sample> {
        match f {
            Found::Refused => Some(Sample::Refused),
            Found::Read { from, to, .. } => {
                let at = |t: Instant| {
                    self.bytes
                        .iter()
                        .min_by_key(|(x, _)| if *x > t { *x - t } else { t - *x })
                        .copied()
                };
                let ((t0, b0), (t1, b1)) = (at(from)?, at(to)?);
                let secs = t1.saturating_duration_since(t0).as_secs_f64();
                if secs < 0.5 {
                    return None;
                }
                Some(Sample::Took {
                    extra: f.speed()?,
                    before: self.before as u64,
                    during: (b1.saturating_sub(b0) as f64 / secs) as u64,
                })
            }
            Found::Nothing => None,
        }
    }

    /// The share of its receiving connections' time spent on the disk while measured.
    fn disk_share(&self) -> Option<f64> {
        let (first, last) = (self.disk.first()?, self.disk.last()?);
        let secs = last.0.saturating_duration_since(first.0).as_secs_f64();
        let conns = self.disk.iter().map(|d| d.2).max()?.max(1) as f64;
        (secs >= 1.0).then(|| {
            (last.1.saturating_sub(first.1).as_secs_f64() / (secs * conns)).clamp(0.0, 1.0)
        })
    }

    pub fn show(&mut self, ctx: &egui::Context) -> WhyAction {
        self.looked();
        let extra = grow_extra(ctx, KEY);
        let heading = match self.look {
            // i18n: the window that says what keeps a download from its server (right-click → Why doesn't it connect?)
            Some(_) => "Why doesn't it connect?",
            // i18n: the window that says what holds a download back (right-click → Why is it slow?)
            None => "Why is it slow?",
        };
        let out = window(
            ctx,
            KEY,
            heading,
            [W, 178.0 + extra],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::LIGHT_TEXT();
                let grey = winui::LIGHT_DISABLED();
                let (rect, cut) = winui::text_fit(
                    &p,
                    o.x + 16.0,
                    o.y + 24.0,
                    &crate::i18n::isolate(&self.name),
                    grey,
                    o.x + W - 16.0,
                );
                if cut {
                    winui::full_on_hover(ui, rect, "why-name", &self.name);
                }
                // Where the text ends: the window grows to keep the buttons under it.
                let mut bottom = 90.0f32;
                let mut fix_shown = None;
                match &self.found {
                    None => {
                        let (doing, takes) = match self.look {
                            // i18n: "Why doesn't it connect?" while DDM asks the server, the proxy and the system's test page (a few seconds)
                            Some(_) => (crate::i18n::t("Looking for the cause..."), look::WAIT * 2),
                            // i18n: "Why is it slow?" while it measures (a few seconds)
                            None => (crate::i18n::t("Measuring..."), READS),
                        };
                        winui::text_font(
                            &p,
                            winui::tahoma_title(),
                            o.x + 16.0,
                            o.y + 54.0,
                            doing,
                            ink,
                        );
                        let f = (self.opened.elapsed().as_secs_f32() / takes.as_secs_f32())
                            .clamp(0.0, 1.0);
                        winui::meter(&p, r(o, 16.0, 72.0, W - 32.0, 10.0), f);
                        ui.ctx().request_repaint_after(Duration::from_millis(100));
                    }
                    Some(found) => {
                        let (main, fix) = &found[0];
                        winui::text_font(
                            &p,
                            winui::tahoma_title(),
                            o.x + 16.0,
                            o.y + 54.0,
                            &main.title(),
                            ink,
                        );
                        let lines = winui::paragraph(
                            &p,
                            o.x + 16.0,
                            o.y + 76.0,
                            &main.sentence(&self.facts),
                            ink,
                            o.x + W - 16.0,
                            14.0,
                        );
                        let mut y = 76.0 + 14.0 * lines.max(1) as f32 + 8.0;
                        for (other, _) in found.iter().skip(1).take(2) {
                            winui::fit(
                                ui,
                                &p,
                                o.x + 16.0,
                                o.y + y,
                                &crate::i18n::fmt(
                                    // i18n: "Why is it slow?": another finding under the main one; {finding} is its title
                                    crate::i18n::t("Also: {finding}"),
                                    &[("finding", &other.title())],
                                ),
                                ink,
                                o.x + W - 16.0,
                                ("why-also", y as i32),
                            );
                            y += 16.0;
                        }
                        let measured = match &self.look {
                            Some(look) => words::evidence(&look.asked),
                            None => evidence(&self.facts),
                        };
                        if !measured.is_empty() {
                            winui::fit(
                                ui,
                                &p,
                                o.x + 16.0,
                                o.y + y + 4.0,
                                &measured,
                                grey,
                                o.x + W - 16.0,
                                "why-measured",
                            );
                            y += 16.0;
                        }
                        bottom = y;
                        fix_shown = fix.filter(|f| f.here());
                    }
                }
                // The buttons sit at 145 in a window of 178: the text ends 12 px above them.
                grow_px(ui.ctx(), KEY, bottom + 12.0 - 145.0);
                let o = o + vec2(0.0, extra);
                let mut action = WhyAction::None;
                if let Some(fix) = fix_shown {
                    let label = fix_label(fix);
                    let w = winui::text_width(&p, &label).ceil() + 24.0;
                    if winui::button_light(
                        ui,
                        r(o, 16.0, 145.0, w.max(96.0), 23.0),
                        &label,
                        ButtonKind::Default,
                        false,
                    )
                    .clicked()
                    {
                        action = WhyAction::Fix(fix);
                    }
                }
                let [again_at, close_at] = winui::buttons_to_right(
                    &p,
                    W - 16.0,
                    8.0,
                    &[("Again", 80.0), ("Close", 80.0)],
                    200.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                let measuring = self.found.is_none();
                let again = winui::button_light(
                    ui,
                    r(o, again_at.0, 145.0, again_at.1, 23.0),
                    // i18n: button in "Why is it slow?": measure again
                    "Again",
                    if measuring {
                        ButtonKind::Disabled
                    } else {
                        ButtonKind::Normal
                    },
                    false,
                )
                .clicked();
                let close = winui::button_light(
                    ui,
                    r(o, close_at.0, 145.0, close_at.1, 23.0),
                    "Close",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if close || winui::escape_pressed(ui) {
                    return Outcome::Done(WhyAction::Close);
                }
                if again && !measuring {
                    return Outcome::Done(WhyAction::Again);
                }
                match action {
                    WhyAction::None => Outcome::Open,
                    a => Outcome::Done(a),
                }
            },
        );
        match out {
            Outcome::Open => WhyAction::None,
            Outcome::Closed => WhyAction::Close,
            Outcome::Done(a) => a,
        }
    }

    /// Shown with these findings at once (the screenshots' `/show why-slow:<case>`).
    pub fn with_findings(mut self, facts: Facts) -> Self {
        self.found = Some(slow(&facts));
        self.facts = facts;
        self
    }

    /// Shown with what `seen` says, at once (`/show why-slow:<case>`).
    pub fn with_seen(id: u64, name: String, seen: connect::Seen) -> Self {
        let asked = look::asked(&seen.host);
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Some(seen)));
        Self::unconnected(id, name, look::Running { seen, asked })
    }
}

/// What holds it back, as the window tells it.
fn slow(facts: &Facts) -> Vec<(Told, Option<Fix>)> {
    let found = diagnose(facts).into_iter();
    found.map(|(f, fix)| (Told::Slow(f), fix)).collect()
}

fn speed(bps: u64) -> String {
    crate::model::rate(bps as f64)
}

/// The finding in a few words.
pub fn title(f: Finding) -> String {
    let t = |s: &'static str| crate::i18n::t(s).to_owned();
    match f {
        // i18n: "Why is it slow?" headline: the download waits for the network (metered, cheap hours, a cap)
        Finding::Waiting(_) => t("It's waiting"),
        // i18n: "Why is it slow?" headline
        Finding::NotRunning => t("It isn't downloading"),
        // i18n: "Why is it slow?" headline: too early to measure
        Finding::Starting => t("Just started"),
        // i18n: "Why is it slow?" headline
        Finding::OwnLimit(_) => t("The Speed Limiter holds it"),
        // i18n: "Why is it slow?" headline: the limit for all downloads together (Speed Limiter settings)
        Finding::AllLimit(_) => t("The limit for all downloads holds it"),
        // i18n: "Why is it slow?" headline: a call, a stream or a game uses the connection, and DDM leaves it room
        Finding::OtherApps { .. } => t("Another app needs the line"),
        // i18n: "Why is it slow?" headline
        Finding::Disk(_) => t("Your disk is the limit"),
        // i18n: "Why is it slow?" headline of a torrent
        Finding::FewPeers(_) => t("Few peers share this torrent"),
        Finding::ServerConnections(n) => crate::i18n::fmt(
            // i18n: "Why is it slow?" headline: the download's server refuses more connections than {n}
            &crate::i18n::tn(
                u64::from(n),
                "The server allows {n} connection",
                "The server allows {n} connections",
            ),
            &[("n", &crate::i18n::integer(u64::from(n)))],
        ),
        // i18n: "Why is it slow?" headline: the server doesn't split the file into parts (no ranges)
        Finding::OneConnection => t("The server sends it over one connection"),
        // i18n: "Why is it slow?" headline
        Finding::PerConnection { .. } => t("The server limits each connection"),
        // i18n: "Why is it slow?" headline: the user's internet connection (or Wi-Fi) is full
        Finding::Line { .. } => t("Your connection is full"),
        // i18n: "Why is it slow?" headline: the server gives this download no more, whatever DDM does
        Finding::ServerTotal(_) => t("The server sends no faster"),
        // i18n: "Why is it slow?" headline
        Finding::Unstable(_) => t("Connections keep dropping"),
        // i18n: "Why is it slow?" headline: looking up the server's address (DNS) takes long
        Finding::SlowDns(_) => t("Finding the server takes long"),
        // i18n: "Why is it slow?" headline: the download goes through a proxy server, which may be what holds it
        Finding::Proxy(_) => t("It goes through a proxy"),
        // i18n: "Why is it slow?" headline: the computer's Wi-Fi connection is what holds the speed
        Finding::Wifi(_) => t("Your Wi-Fi is the limit"),
        // i18n: "Why is it slow?" headline: nothing slows the download
        Finding::Fine(_) => t("Nothing holds it back"),
    }
}

/// The finding in a sentence.
pub fn sentence(f: Finding, facts: &Facts) -> String {
    use crate::i18n::{fmt, t};
    match f {
        Finding::Waiting(reason) => super::reason_long(reason),
        // i18n: "Why is it slow?" for a download that is stopped or finished
        Finding::NotRunning => t("Start it, then ask again.").to_owned(),
        // i18n: "Why is it slow?" for a download that started a moment ago
        Finding::Starting => {
            t("Ask again in a few seconds, once it has a speed to measure.").to_owned()
        }
        Finding::OwnLimit(l) => fmt(
            // i18n: "Why is it slow?"; {speed} the limit (120 KB/sec)
            t("It's limited to {speed}."),
            &[("speed", &speed(l))],
        ),
        Finding::AllLimit(l) => fmt(
            // i18n: "Why is it slow?"; {speed} the limit for all downloads together
            t("All downloads together are limited to {speed}."),
            &[("speed", &speed(l))],
        ),
        Finding::OtherApps { limit, queue } => fmt(
            // i18n: "Why is it slow?": the line's delay rose by {ms} milliseconds (another app's traffic), so DDM holds its downloads to {speed}
            t(
                "A call, a stream or a game is using your connection: its delay rose by {ms} ms, so DDM leaves it room and downloads at {speed}. It takes everything back when the line is free.",
            ),
            &[
                ("ms", &crate::i18n::integer(queue.as_millis() as u64)),
                ("speed", &speed(limit)),
            ],
        ),
        Finding::Disk(share) => fmt(
            // i18n: "Why is it slow?"; {percent} of the connections' time spent waiting for the disk
            t(
                "Its connections spent {percent} of their time waiting for the disk. A faster drive, or fewer programs writing to it, helps.",
            ),
            &[("percent", &crate::i18n::percent(share, 0))],
        ),
        Finding::FewPeers(s) => fmt(
            // i18n: "Why is it slow?" of a torrent; {live} peers connected, {seen} peers found
            t("{live} connected of {seen} found. More trackers can find more."),
            &[
                ("live", &crate::i18n::integer(s.live as u64)),
                ("seen", &crate::i18n::integer(s.seen as u64)),
            ],
        ),
        // i18n: "Why is it slow?" when the server refuses more connections
        Finding::ServerConnections(_) => {
            t("It turns more away. Another mirror, or a quieter hour, may be faster.").to_owned()
        }
        // i18n: "Why is it slow?" when the server doesn't send parts of the file (no ranges)
        Finding::OneConnection => {
            t("It doesn't send the file in parts, so more connections can't help.").to_owned()
        }
        Finding::PerConnection { each, conns } => {
            let n = u64::from(conns);
            let template = if matches!(facts.sample, Some(Sample::Took { .. })) {
                // i18n: "Why is it slow?"; {n} connections, {speed} each; the test connection got as much without slowing the others
                crate::i18n::tn(
                    n,
                    "Its {n} connection gets about {speed}; one more got as much without slowing it. More connections add speed.",
                    "Each of its {n} connections gets about {speed}; one more got as much without slowing the others. More connections add speed.",
                )
            } else {
                // i18n: "Why is it slow?"; {n} connections, {speed} each
                crate::i18n::tn(
                    n,
                    "Its {n} connection gets about {speed}. More connections add speed.",
                    "Each of its {n} connections gets about {speed}. More connections add speed.",
                )
            };
            fmt(
                &template,
                &[("n", &crate::i18n::integer(n)), ("speed", &speed(each))],
            )
        }
        Finding::Line { total, best } => fmt(
            // i18n: "Why is it slow?"; {speed} all downloads together now, {best} the most this connection gave lately
            t(
                "All downloads together get {speed}, about the most this line has given lately ({best}). On Wi-Fi, nearer the router helps.",
            ),
            &[("speed", &speed(total)), ("best", &speed(best))],
        ),
        Finding::ServerTotal(rate) => fmt(
            // i18n: "Why is it slow?"; {speed} what this server gives the download
            t("Your line has room, but this server gives it {speed} however many connections ask."),
            &[("speed", &speed(rate))],
        ),
        Finding::Unstable(n) => fmt(
            // i18n: "Why is it slow?"; {n} connections waiting to try again
            &crate::i18n::tn(
                n as u64,
                "{n} connection is trying again. The server or the network is unsteady.",
                "{n} connections are trying again. The server or the network is unsteady.",
            ),
            &[("n", &crate::i18n::integer(n as u64))],
        ),
        Finding::SlowDns(d) => fmt(
            // i18n: "Why is it slow?"; {seconds} how long looking up the server's address took (2.4)
            t(
                "Looking up the server's address took {seconds} s, and every new connection waits for it. A faster DNS server helps.",
            ),
            &[("seconds", &crate::i18n::decimal(d.as_secs_f64(), 1))],
        ),
        Finding::Proxy(rate) => fmt(
            // i18n: "Why is it slow?"; {speed} what the download gets through the proxy server
            t(
                "Everything goes through your proxy, which gives it {speed} while your line has room. Another proxy, or none, may be faster.",
            ),
            &[("speed", &speed(rate))],
        ),
        Finding::Wifi(w) => match w.rate {
            Some(rate) => fmt(
                // i18n: "Why is it slow?"; {percent} the Wi-Fi's signal strength, {speed} the rate the Wi-Fi link runs at
                t(
                    "Its signal is {percent}, and the link runs at {speed}, about twice what it carries. Nearer the router, or a cable, is faster.",
                ),
                &[
                    (
                        "percent",
                        &crate::i18n::percent(f64::from(w.signal) / 100.0, 0),
                    ),
                    ("speed", &speed(rate)),
                ],
            ),
            None => fmt(
                // i18n: "Why is it slow?"; {percent} the Wi-Fi's signal strength
                t("Its signal is {percent}. Nearer the router, or a cable, is faster."),
                &[(
                    "percent",
                    &crate::i18n::percent(f64::from(w.signal) / 100.0, 0),
                )],
            ),
        },
        Finding::Fine(rate) => fmt(
            // i18n: "Why is it slow?" when nothing slows it; {speed} its speed
            t("It gets {speed}. Your line, the server and DDM all have room."),
            &[("speed", &speed(rate))],
        ),
    }
}

/// The fix's button.
pub fn fix_label(f: Fix) -> String {
    let t = |s: &'static str| crate::i18n::t(s).to_owned();
    match f {
        // i18n: button: start a download that waits for the network (metered, cheap hours, a cap) now
        Fix::DownloadAnyway => t("Download anyway"),
        // i18n: button in "Why is it slow?": turn the Speed Limiter off for this download
        Fix::LimiterOff => t("Turn the limiter off"),
        // i18n: button in "Why is it slow?": opens Speed Limiter settings
        Fix::AllLimitSettings => t("Speed Limiter settings..."),
        // i18n: button in "Why is it slow?": untick "Leave room for other apps"
        Fix::TakeAllSpeed => t("Take all the speed"),
        Fix::Connections(n) => crate::i18n::fmt(
            // i18n: button in "Why is it slow?": let the download open {n} connections to its server
            crate::i18n::t("Use {n} connections"),
            &[("n", &crate::i18n::integer(u64::from(n)))],
        ),
        // i18n: button in "Why is it slow?" of a torrent: opens Add trackers
        Fix::AddTrackers => t("Add trackers..."),
        // i18n: button in "Why is it slow?": opens Options → Connection → DNS
        Fix::DnsSettings => t("DNS settings..."),
        // i18n: button in "Why is it slow?": opens Options → Proxy / Socks
        Fix::ProxySettings => t("Proxy settings..."),
        // i18n: button in "Why doesn't it connect?": opens Options → Connection
        Fix::ConnectionSettings => t("Connection settings..."),
        // i18n: button in "Why doesn't it connect?": opens the network's own sign-in page (a hotel's Wi-Fi) in the browser
        Fix::SignIn => t("Open the sign-in page"),
        // i18n: button in "Why doesn't it connect?": shows the server's certificate, to allow it or not
        Fix::Certificate => t("Look at the certificate..."),
        Fix::System(page) => match page {
            // i18n: button in "Why doesn't it connect?": opens the system's network settings
            SystemPage::Network => t("Network settings..."),
            // i18n: button in "Why doesn't it connect?": opens the system's date and time settings
            SystemPage::Clock => t("Set the clock..."),
            // i18n: button in "Why doesn't it connect?": opens Windows Defender Firewall's rules
            SystemPage::Firewall => t("Firewall rules..."),
        },
        // i18n: button in "Why doesn't it connect?": start the failed download again
        Fix::TryAgain => t("Try again"),
    }
}

/// What was measured, in a line: connections, the line's best, the delay, the disk.
fn evidence(f: &Facts) -> String {
    let mut parts: Vec<String> = Vec::new();
    let receiving = f.conns.iter().filter(|c| c.receiving).count();
    if f.engine && receiving > 0 {
        parts.push(crate::i18n::fmt(
            // i18n: "Why is it slow?", what was measured: {n} connections receiving
            &crate::i18n::tn(receiving as u64, "{n} connection", "{n} connections"),
            &[("n", &crate::i18n::integer(receiving as u64))],
        ));
    }
    if let Some(Sample::Took { extra, .. }) = f.sample {
        parts.push(crate::i18n::fmt(
            // i18n: "Why is it slow?", what was measured: the test connection's speed
            crate::i18n::t("test {speed}"),
            &[("speed", &speed(extra))],
        ));
    }
    if let Some(b) = f.line_best {
        parts.push(crate::i18n::fmt(
            // i18n: "Why is it slow?", what was measured: the most all downloads together got on this connection lately
            crate::i18n::t("line's best {speed}"),
            &[("speed", &speed(b))],
        ));
    }
    let status = super::status();
    if let Some(q) = status.queue {
        parts.push(crate::i18n::fmt(
            // i18n: "Why is it slow?", what was measured: the line's queueing delay in milliseconds
            crate::i18n::t("delay +{ms} ms"),
            &[("ms", &crate::i18n::integer(q.as_millis() as u64))],
        ));
    }
    if let Some(d) = f.disk_share {
        parts.push(crate::i18n::fmt(
            // i18n: "Why is it slow?", what was measured: the share of time spent waiting for the disk
            crate::i18n::t("disk {percent}"),
            &[("percent", &crate::i18n::percent(d, 0))],
        ));
    }
    parts.join(" · ")
}
