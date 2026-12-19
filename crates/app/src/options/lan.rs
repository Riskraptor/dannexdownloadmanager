//! Options → Remote, LAN Boost (crates/lan): Pair with DDM..., the window that pairs this DDM with
//! another one on the home network: each lists the other while both windows are open, one is
//! picked, both show the same code, and Pair is clicked on both.

use super::*;

impl OptionsDialog {
    /// With Remote → Pair with DDM... open (`/show options:lanpair`); `to`: the DDM of that
    /// name is picked once listed (`options:lanpair:NAME`, screenshots).
    pub fn with_lan_pairing(mut self, to: Option<String>) -> Self {
        self.page = REMOTE_PAGE;
        self.pair_lan();
        self.lan_pair_to = to;
        self
    }

    /// The Pair window showing `sample` (screenshots: off the screens only).
    pub fn with_lan_sample(mut self, sample: &str) -> Self {
        let name = "Study PC".to_owned();
        self.lan_pair_sample = match sample {
            "joining" => Some(mdm_lan::PairView::Joining(name)),
            "waiting" => Some(mdm_lan::PairView::Code {
                name,
                code: "482913".to_owned(),
                here: true,
                there: false,
                prompted: false,
            }),
            _ => None,
        }
        .filter(|_| crate::offscreen());
        self
    }

    /// Remote → Pair with DDM...: LAN Boost starts as the page says (Cancel puts it back), and
    /// this DDM shows itself to the others whose window is open.
    pub(super) fn pair_lan(&mut self) {
        if let Some(l) = &self.lan {
            let mut s = self.s.clone();
            s.remote_port = self.remote_port();
            if let Some(r) = &self.remote {
                crate::remote::listen(r, crate::remote::config(&s));
            }
            crate::lan::apply(l, &s);
            l.open_pairing();
        }
        self.sub = Some(Sub::PairLan);
    }

    /// The Pair with DDM window. False when it closes.
    pub(super) fn lan_pair_window(&mut self, ctx: &egui::Context) -> bool {
        let Some(lan) = self.lan.clone() else {
            return false;
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        if let (Some(to), mdm_lan::PairView::Looking(found)) = (&self.lan_pair_to, lan.pairing())
            && let Some(f) = found.iter().find(|f| f.name.eq_ignore_ascii_case(to))
        {
            lan.pair_with(f);
            self.lan_pair_to = None;
        }
        let sample = self.lan_pair_sample.clone();
        let out = window(
            ctx,
            "opt-lan-pair",
            // i18n: window title: Options → Remote → Pair with DDM... (LAN Boost: pairs this DDM with another computer's DDM on the home network; keep DDM as it is)
            "Pair with DDM",
            [340.0, 290.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let view = sample.clone().unwrap_or_else(|| lan.pairing());
                let done = matches!(view, mdm_lan::PairView::Paired(_));
                let close = winui::button_light(
                    ui,
                    r(o, 254.0, 257.0, 73.0, 21.0),
                    if done { "Done" } else { "Close" },
                    if done {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Normal
                    },
                    false,
                )
                .clicked();
                let line = |y: f32, s: &str, ink: egui::Color32| {
                    winui::paragraph(&p, o.x + 14.0, o.y + y, s, ink, o.x + 326.0, 14.0);
                };
                match view {
                    mdm_lan::PairView::Closed | mdm_lan::PairView::Looking(_) => {
                        let found = match lan.pairing() {
                            mdm_lan::PairView::Looking(f) => f,
                            _ => Vec::new(),
                        };
                        line(
                            24.0,
                            // i18n: Options → Remote → Pair with DDM: what to do; the other computer's DDM then asks its person, with the same code
                            crate::i18n::t("Click the computer to pair with: its DDM asks there."),
                            LIGHT_TEXT(),
                        );
                        // Why another computer may be missing, and what to do there.
                        let hints = lan.pair_hints();
                        let why = if hints.no_names {
                            // i18n: Options → Remote → Pair with DDM: DDM can't look for the others by name here (another program holds the port mDNS needs); "Pair with DDM" is this window's title on the other computer
                            crate::i18n::t("Another program holds port 5353 here: only computers whose Pair with DDM window is open are listed.").to_owned()
                        } else if !hints.lan_off.is_empty() {
                            let names: Vec<String> = hints
                                .lan_off
                                .iter()
                                .map(|n| crate::i18n::isolate(n))
                                .collect();
                            crate::i18n::fmt(
                                // i18n: Options → Remote → Pair with DDM: these computers have DDM, with LAN Boost off; {devices} = their names; keep "LAN Boost" as it is
                                crate::i18n::t(
                                    "LAN Boost is off on {devices}: turn it on there in Options → Remote.",
                                ),
                                &[("devices", &names.join(crate::regional::comma()))],
                            )
                        } else {
                            // i18n: Options → Remote → Pair with DDM: what to check when a computer isn't listed; keep "LAN Boost" as it is
                            crate::i18n::t("Not listed? On it, turn on LAN Boost, and let DDM through its firewall on private networks.").to_owned()
                        };
                        line(200.0, &why, LIGHT_DISABLED());
                        if found.is_empty() {
                            // The computers' places while none is listed: their buttons come there.
                            if let Some(alpha) =
                                crate::loading::shown(ui, egui::Id::unique("lan-looking"), true)
                            {
                                crate::loading::bones(
                                    ui,
                                    &p,
                                    LIGHT_BG(),
                                    alpha,
                                    (0..2).map(|k| r(o, 14.0, 54.0 + 28.0 * k as f32, 312.0, 23.0)),
                                );
                            }
                            line(
                                128.0,
                                // i18n: Options → Remote → Pair with DDM: no other DDM found yet
                                crate::i18n::t("Looking for DDMs on this network..."),
                                LIGHT_DISABLED(),
                            );
                        }
                        for (k, f) in found.iter().take(5).enumerate() {
                            let y = 54.0 + 28.0 * k as f32;
                            let label = crate::i18n::isolate(&f.name);
                            if winui::button_light(
                                ui,
                                r(o, 14.0, y, 312.0, 23.0),
                                &label,
                                ButtonKind::Normal,
                                false,
                            )
                            .clicked()
                            {
                                lan.pair_with(f);
                            }
                        }
                    }
                    mdm_lan::PairView::Joining(name) => {
                        let lines = winui::paragraph(
                            &p,
                            o.x + 14.0,
                            o.y + 24.0,
                            &crate::i18n::fmt(
                                // i18n: Options → Remote → Pair with DDM: connecting to the computer picked; {device} = its name
                                crate::i18n::t("Connecting to {device}..."),
                                &[("device", &crate::i18n::isolate(&name))],
                            ),
                            LIGHT_TEXT(),
                            o.x + 326.0,
                            14.0,
                        );
                        // How long it takes isn't known: the moving bar under the line.
                        if crate::loading::shown(ui, egui::Id::unique("lan-joining"), true)
                            .is_some()
                        {
                            let y = 24.0 + 14.0 * lines.max(1) as f32;
                            crate::loading::busy_bar(
                                ui,
                                &p,
                                Rect::from_min_size(o + vec2(14.0, y), vec2(312.0, 4.0)),
                            );
                        }
                    }
                    mdm_lan::PairView::Code {
                        name,
                        code,
                        here,
                        there,
                        prompted,
                    } => {
                        let who = crate::i18n::isolate(&name);
                        if prompted {
                            line(
                                184.0,
                                &crate::i18n::fmt(
                                    // i18n: Options → Remote → Pair with DDM: the other computer's DDM asks its person to pair, with this code; {device} = its name
                                    crate::i18n::t(
                                        "DDM on {device} asks there: Pair on both if the codes match.",
                                    ),
                                    &[("device", &who)],
                                ),
                                LIGHT_DISABLED(),
                            );
                        }
                        line(
                            24.0,
                            &crate::i18n::fmt(
                                // i18n: Options → Remote → Pair with DDM: compare the code shown with the other computer's; {device} = its name
                                crate::i18n::t("{device} shows this code too:"),
                                &[("device", &who)],
                            ),
                            LIGHT_TEXT(),
                        );
                        let big = egui::FontId::new(30.0, winui::tahoma_bold().family);
                        let shown = crate::i18n::ltr(&mdm_lan::pair::protocol::shown(&code));
                        let w = winui::text_width_font(&p, big.clone(), &shown);
                        winui::text_font(
                            &p,
                            big,
                            o.x + ((340.0 - w) / 2.0).floor(),
                            o.y + 92.0,
                            &shown,
                            LIGHT_TEXT(),
                        );
                        if here {
                            line(
                                124.0,
                                &crate::i18n::fmt(
                                    // i18n: Options → Remote → Pair with DDM: Pair was clicked here; waiting for the other computer's click; {device} = its name
                                    crate::i18n::t("Waiting for {device}..."),
                                    &[("device", &who)],
                                ),
                                LIGHT_DISABLED(),
                            );
                            crate::loading::busy_bar(
                                ui,
                                &p,
                                Rect::from_min_size(o + vec2(14.0, 136.0), vec2(312.0, 4.0)),
                            );
                        } else {
                            if there {
                                line(
                                    124.0,
                                    &crate::i18n::fmt(
                                        // i18n: Options → Remote → Pair with DDM: the other computer clicked Pair already; {device} = its name
                                        crate::i18n::t("{device} is ready."),
                                        &[("device", &who)],
                                    ),
                                    LIGHT_TEXT(),
                                );
                            }
                            if winui::button_light(
                                ui,
                                r(o, 60.0, 150.0, 106.0, 23.0),
                                // i18n: Options → Remote → Pair with DDM: button: the codes match, pair the two computers
                                "Pair",
                                ButtonKind::Default,
                                false,
                            )
                            .clicked()
                                || winui::enter_pressed(ui)
                            {
                                lan.approve();
                            }
                        }
                        // Another code over there: this try fails (and counts toward the lock).
                        if winui::button_light(
                            ui,
                            r(o, 174.0, 150.0, 106.0, 23.0),
                            // i18n: Options → Remote → Pair with DDM: button: the other computer shows another code (stops this pairing)
                            "Codes differ",
                            ButtonKind::Normal,
                            false,
                        )
                        .clicked()
                        {
                            lan.reject();
                        }
                    }
                    mdm_lan::PairView::Paired(name) => line(
                        24.0,
                        &crate::i18n::fmt(
                            // i18n: Options → Remote → Pair with DDM: done; {device} = the other computer's name
                            crate::i18n::t("{device} is paired."),
                            &[("device", &crate::i18n::isolate(&name))],
                        ),
                        LIGHT_TEXT(),
                    ),
                    mdm_lan::PairView::Failed(why) => {
                        let text = match why {
                            // i18n: Options → Remote → Pair with DDM: the other computer cancelled, or closed its window
                            mdm_lan::pair::Failure::Refused => {
                                crate::i18n::t("The other computer cancelled.")
                            }
                            // i18n: Options → Remote → Pair with DDM: the other computer couldn't be reached
                            mdm_lan::pair::Failure::Unreachable => {
                                crate::i18n::t("The other computer can't be reached.")
                            }
                            // i18n: Options → Remote → Pair with DDM: Pair wasn't clicked on both computers in time
                            mdm_lan::pair::Failure::TimedOut => crate::i18n::t("The code ran out."),
                            // i18n: Options → Remote → Pair with DDM: the person clicked Codes differ; the computers weren't paired
                            mdm_lan::pair::Failure::Mismatch => {
                                crate::i18n::t("The codes differ: not paired.")
                            }
                        };
                        line(24.0, text, crate::theme::colors().error_strong);
                        if winui::button_light(
                            ui,
                            r(o, 14.0, 54.0, 100.0, 21.0),
                            // i18n: Options → Remote → Pair with DDM: button: start pairing again
                            "Try again",
                            ButtonKind::Normal,
                            false,
                        )
                        .clicked()
                        {
                            lan.open_pairing();
                        }
                    }
                    mdm_lan::PairView::Locked(left) => {
                        line(
                            24.0,
                            &crate::i18n::fmt(
                                // i18n: Options → Remote → Pair with DDM: after several failed tries pairing is locked for a while; {time} = minutes:seconds ("9:58")
                                crate::i18n::t("Too many tries. Pairing is locked for {time}."),
                                &[(
                                    "time",
                                    &format!("{}:{:02}", left.as_secs() / 60, left.as_secs() % 60),
                                )],
                            ),
                            crate::theme::colors().error_strong,
                        );
                    }
                }
                if close || winui::escape_pressed(ui) || (done && winui::enter_pressed(ui)) {
                    Outcome::<()>::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        matches!(out, Outcome::Open)
    }
}
