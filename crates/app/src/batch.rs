//! File → Add batch download (notes/ui-spec/scheduler-and-misc.md §3): an address with an
//! asterisk, replaced by numbers or letters over a range, previewed before it is added.

use egui::{Pos2, Ui, vec2};

use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_TEXT, r, text};

pub struct Batch {
    address: String,
    letters: bool,
    from: String,
    to: String,
    size: String,
    auth: bool,
    login: String,
    password: String,
    /// Where they all go (empty: each to its category's folder).
    folder: String,
    focused: bool,
    /// The pattern's addresses (or why none), and the inputs they were made from.
    cached: Option<(PatternKey, Result<Vec<url::Url>, &'static str>)>,
    /// The clipboard's address, read off the window's thread (#661).
    clip: crate::clipboard::Prefill,
}

/// What a pattern's addresses are made from: address, letters, from, to, size.
type PatternKey = (String, bool, String, String, String);

/// What OK adds: the addresses, the folder chosen for them, and the login if one was given.
pub struct Added {
    pub urls: Vec<url::Url>,
    pub folder: Option<std::path::PathBuf>,
    pub login: Option<(String, String)>,
}

impl Added {
    /// Where the file `name` goes: the folder chosen for all of them, else its category's.
    pub fn place(
        &self,
        name: &str,
        category: impl FnOnce() -> std::path::PathBuf,
    ) -> std::path::PathBuf {
        let dir = self.folder.clone().unwrap_or_else(category);
        mdm_engine::naming::guess(&dir, name)
    }
}

impl Batch {
    /// Pre-filled from the clipboard when it holds an http(s) or ftp(s) address, as IDM's: read
    /// off the window's thread, the address put in the box on the frame it comes.
    pub fn new(from_clipboard: bool) -> Self {
        Batch {
            address: String::new(),
            letters: false,
            from: "0".into(),
            to: "10".into(),
            size: "1".into(),
            auth: false,
            login: String::new(),
            password: String::new(),
            folder: String::new(),
            focused: false,
            cached: None,
            clip: if from_clipboard {
                crate::clipboard::Prefill::ask()
            } else {
                Default::default()
            },
        }
    }

    /// The clipboard's text as the address, when it is one DDM downloads and the box is still
    /// empty (nothing typed meanwhile).
    fn fill_from_clipboard(&mut self, clip: &str) {
        let clip = clip.trim();
        if self.address.is_empty() && url::Url::parse(clip).is_ok_and(|u| mdm_engine::supported(&u))
        {
            self.address = clip.to_owned();
        }
    }

    /// The addresses the pattern stands for (empty while it isn't valid).
    #[cfg(test)]
    fn expand(&self) -> Vec<url::Url> {
        self.pattern().unwrap_or_default()
    }

    /// The addresses the pattern stands for, or why there are none (English, marked).
    fn pattern(&self) -> Result<Vec<url::Url>, &'static str> {
        let Some((head, tail)) = self.address.trim().split_once('*') else {
            // i18n: why Batch download's OK is greyed
            return Err(crate::i18n::mark(
                "Put a * in the address where the numbers or letters go",
            ));
        };
        if tail.contains('*') {
            // i18n: why Batch download's OK is greyed
            return Err(crate::i18n::mark("Use one * only"));
        }
        let width: usize = self.size.parse().unwrap_or(1).clamp(1, 10);
        let parts: Vec<String> = if self.letters {
            let (Some(a), Some(b)) = (self.from.chars().next(), self.to.chars().next()) else {
                // i18n: why Batch download's OK is greyed
                return Err(crate::i18n::mark("Type a letter in From and in To"));
            };
            if !a.is_ascii_alphabetic() || !b.is_ascii_alphabetic() {
                return Err(crate::i18n::mark("Type a letter in From and in To"));
            }
            // In From's case (Z to a would run through [\]^_` between the cases).
            let b = if a.is_ascii_uppercase() {
                b.to_ascii_uppercase()
            } else {
                b.to_ascii_lowercase()
            };
            if a > b {
                // i18n: why Batch download's OK is greyed
                return Err(crate::i18n::mark("From must come before To"));
            }
            // One letter per file; the wildcard size applies to numbers.
            (a..=b).map(|c| c.to_string()).collect()
        } else {
            let (Ok(a), Ok(b)) = (self.from.parse::<u64>(), self.to.parse::<u64>()) else {
                // i18n: why Batch download's OK is greyed
                return Err(crate::i18n::mark("Type a number in From and in To"));
            };
            if a > b {
                return Err(crate::i18n::mark("From must come before To"));
            }
            if b - a > 100_000 {
                // i18n: why Batch download's OK is greyed
                return Err(crate::i18n::mark(
                    "That is more than 100,000 files: make the range smaller",
                ));
            }
            (a..=b).map(|n| format!("{n:0width$}")).collect()
        };
        let urls: Vec<url::Url> = parts
            .iter()
            .filter_map(|p| crate::model::parse_address(&format!("{head}{p}{tail}")).ok())
            .filter(mdm_engine::supported)
            .collect();
        if urls.is_empty() {
            // i18n: why Batch download's OK is greyed
            return Err(crate::i18n::mark(
                "The address must start with http://, https:// or ftp://",
            ));
        }
        Ok(urls)
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Added> {
        if let Some(clip) = self.clip.take() {
            self.fill_from_clipboard(&clip);
        }
        // Worked out again only when the pattern changes (up to 100,000 addresses).
        let key = (
            self.address.clone(),
            self.letters,
            self.from.clone(),
            self.to.clone(),
            self.size.clone(),
        );
        if self.cached.as_ref().is_none_or(|(k, _)| *k != key) {
            let made = self.pattern();
            self.cached = Some((key, made));
        }
        // Lent to the body (not copied each frame), put back after.
        let cached = self.cached.take();
        let (urls, why): (&[url::Url], Option<&'static str>) = match cached.as_ref().map(|(_, r)| r)
        {
            Some(Ok(u)) => (u, None),
            Some(Err(e)) => (&[], Some(*e)),
            None => (&[], None),
        };
        let outcome = window(
            ctx,
            "batch",
            "Batch download",
            [474.0, 421.0],
            false,
            LIGHT_BG(),
            |ui, o| self.body(ui, o, urls, why),
        );
        let out = match outcome {
            Outcome::Done(()) => Outcome::Done(Added {
                urls: urls.to_vec(),
                folder: Some(self.folder.trim())
                    .filter(|f| !f.is_empty())
                    .map(crate::dialogs::resolve_path),
                login: self
                    .auth
                    .then(|| (self.login.clone(), self.password.clone())),
            }),
            Outcome::Closed => Outcome::Closed,
            Outcome::Open => Outcome::Open,
        };
        self.cached = cached;
        out
    }

    /// `why`: why the pattern makes no addresses (OK's tooltip).
    fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        urls: &[url::Url],
        why: Option<&'static str>,
    ) -> Outcome<()> {
        let p = ui.painter().clone();
        let lines = winui::paragraph(
            &p,
            o.x + 11.0,
            o.y + 17.0,
            crate::i18n::t(
                // i18n: Batch download: the explanation at the top (wrapped to the window's width); keep the * and the file names as they are
                "Add a numbered series of files at once, such as img001.jpg, img002.jpg … img100.jpg: type their address with a * where the number or the letter changes.",
            ),
            LIGHT_TEXT(),
            o.x + 464.0,
            13.0,
        );
        text(
            &p,
            o.x + 11.0,
            o.y + 17.0 + 13.0 * lines as f32,
            &crate::i18n::fmt(
                // i18n: {address} = an example web address with a * in the file name
                crate::i18n::t("For example:  {address}"),
                &[(
                    "address",
                    &crate::i18n::ltr("http://www.example.com/pictures/img*.jpg"),
                )],
            ),
            LIGHT_TEXT(),
        );
        // i18n: noun: the web address (URL) pattern
        text(
            &p,
            o.x + 11.0,
            o.y + 86.0,
            crate::i18n::t("Address"),
            LIGHT_TEXT(),
        );
        let edit = winui::edit_light(
            ui,
            r(o, 59.0, 72.0, 405.0, 21.0),
            &mut self.address,
            true,
            false,
        );
        if !self.focused {
            edit.request_focus();
            self.focused = true;
        }

        // Fill the * with: Numbers / Letters, From, To, Digits.
        // i18n: Batch download: group box title: what the * in the address is replaced with (numbers or letters); keep the *
        let caption = crate::i18n::t("Fill the * with");
        let cw = winui::text_width(&p, caption);
        winui::group_box(
            &p,
            r(o, 11.0, 110.0, 453.0, 82.0),
            Some((o.x + 18.0, o.x + 22.0 + cw)),
        );
        text(&p, o.x + 20.0, o.y + 114.0, caption, LIGHT_TEXT());
        // i18n: the * in the address runs through numbers
        let numbers = winui::radio_light(ui, o + vec2(23.0, 129.0), !self.letters, "Numbers", true);
        // i18n: the * in the address runs through letters
        let letters = winui::radio_light(ui, o + vec2(138.0, 129.0), self.letters, "Letters", true);
        let key = winui::radio_keys(ui, &[numbers.clone(), letters.clone()]);
        if (numbers.clicked() || key == Some(0)) && self.letters {
            self.letters = false;
            self.from = "0".into();
            self.to = "10".into();
        }
        if (letters.clicked() || key == Some(1)) && !self.letters {
            self.letters = true;
            self.from = "a".into();
            self.to = "z".into();
        }
        // i18n: label before the first value of the range (an input box follows)
        text(
            &p,
            o.x + 17.0,
            o.y + 173.0,
            crate::i18n::t("From:"),
            LIGHT_TEXT(),
        );
        self.spin(ui, o, 80.0, 115.0, "from");
        // i18n: label before the last value of the range (an input box follows)
        text(
            &p,
            o.x + 161.0,
            o.y + 173.0,
            crate::i18n::t("To:"),
            LIGHT_TEXT(),
        );
        self.spin(ui, o, 204.0, 239.0, "to");
        // A longer translation starts earlier instead of running into the box (down to just
        // after the To box), cut with "..." past that, whole on hover.
        // i18n: Batch download: label before a number box: how many digits each number has, with zeros in front (3: 001, 002...)
        let size_label = crate::i18n::t("Digits");
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 334.0,
            o.y + 173.0,
            size_label,
            LIGHT_TEXT(),
            o.x + 402.0,
            o.x + 270.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "batch-size", size_label);
        }
        self.spin(ui, o, 402.0, 429.0, "size");

        // Log in to the server (the group's title is the checkbox).
        winui::group_box(
            &p,
            r(o, 11.0, 211.0, 453.0, 40.0),
            Some(winui::caption_gap(
                &p,
                o.x + 20.0,
                o.x + 124.0,
                crate::dialogs::LOG_IN,
                true,
            )),
        );
        winui::checkbox_light(
            ui,
            o + vec2(20.0, 205.0),
            &mut self.auth,
            crate::dialogs::LOG_IN,
            true,
        );
        let on = self.auth;
        let ink = if on {
            LIGHT_TEXT()
        } else {
            winui::TEXT_DISABLED()
        };
        // Each caption ends before its box: a longer translation starts earlier (back to the
        // group's inside, or to the box before it), cut with "..." past that.
        winui::label_before(
            ui,
            &p,
            o.x + 85.0,
            o.y + 236.0,
            // i18n: noun: the user name for the server (an input box follows)
            crate::i18n::t("Login"),
            ink,
            o.x + 116.0,
            o.x + 20.0,
        );
        winui::edit_light(
            ui,
            r(o, 116.0, 221.0, 117.0, 23.0),
            &mut self.login,
            on,
            false,
        );
        winui::label_before(
            ui,
            &p,
            o.x + 290.0,
            o.y + 236.0,
            crate::i18n::t("Password"),
            ink,
            o.x + 342.0,
            o.x + 239.0,
        );
        winui::password_light(ui, r(o, 342.0, 221.0, 113.0, 23.0), &mut self.password, on);

        self.save_to(ui, o);

        // Preview: first, second and last file.
        let name = |i: Option<&url::Url>| {
            i.map(|u| mdm_engine::naming::file_name(None, u))
                .unwrap_or_default()
        };
        let rows = [
            // i18n: the first file name the pattern gives (its name follows)
            (crate::i18n::t("First file:"), 302.0, name(urls.first())),
            (crate::i18n::t("Second file:"), 323.0, name(urls.get(1))),
            (
                crate::i18n::t("Last file:"),
                357.0,
                if urls.len() > 1 {
                    name(urls.last())
                } else {
                    String::new()
                },
            ),
        ];
        for (label, y, value) in rows {
            let rc = r(o, 102.0, y, 362.0, 18.0);
            // The caption on the field's text line.
            let base = winui::baseline_in(o.y + y, 18.0);
            text(&p, o.x + 11.0, base, label, LIGHT_TEXT());
            // The shared read-only field (it was a hand-drawn Windows 7 sunken box): the address
            // can be selected and copied, and screen readers read it.
            winui::readonly_file(ui, rc, &value, ("batch-preview", y as i32));
        }
        text(&p, o.x + 23.0, o.y + 351.0, "...", LIGHT_TEXT());
        if urls.len() > 2 {
            // i18n: how many files the pattern gives in all
            let more = crate::i18n::tn(urls.len() as u64, "{n} file", "{n} files");
            text(&p, o.x + 102.0, o.y + 351.0, &more, LIGHT_TEXT());
        }

        let valid = !urls.is_empty();
        // OK and Cancel end at the fields' right edge.
        let ok = winui::button_light(
            ui,
            r(o, 309.0, 388.0, 73.0, 21.0),
            "OK",
            if valid {
                ButtonKind::Default
            } else {
                ButtonKind::Disabled
            },
            false,
        );
        let ok = winui::why_disabled(ok, !valid, why.unwrap_or("")).clicked();
        let cancel = winui::button_light(
            ui,
            r(o, 391.0, 388.0, 73.0, 21.0),
            "Cancel",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        if cancel || winui::escape_pressed(ui) {
            Outcome::Closed
        } else if valid && (ok || winui::enter_pressed(ui)) {
            Outcome::Done(())
        } else {
            Outcome::Open
        }
    }

    /// The folder all of them go to; empty, it says where they go then.
    fn save_to(&mut self, ui: &mut Ui, o: Pos2) {
        const PICK: &str = "batch-folder";
        let p = ui.painter().clone();
        winui::label_before(
            ui,
            &p,
            o.x + 11.0,
            o.y + 279.0,
            crate::i18n::t("Save to"),
            LIGHT_TEXT(),
            o.x + 102.0,
            o.x + 11.0,
        );
        let (browse_x, browse_w) =
            winui::buttons_to_right(&p, 464.0, 8.0, &[("Browse...", 73.0)], 160.0)[0];
        let rc = r(o, 102.0, 264.0, browse_x - 8.0 - 102.0, 23.0);
        let edit = winui::edit_light(ui, rc, &mut self.folder, true, false);
        if self.folder.is_empty() && !edit.has_focus() {
            winui::text_fit(
                &p,
                o.x + 108.0,
                o.y + 279.0,
                // i18n: Batch download: in the empty "Save to" box: where the files go when no folder is chosen
                crate::i18n::t("Each file's category's folder"),
                winui::TEXT_DISABLED(),
                o.x + browse_x - 12.0,
            );
        }
        if winui::button_light(
            ui,
            r(o, browse_x, 265.0, browse_w, 21.0),
            "Browse...",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            let title = crate::i18n::t("Select a folder").to_owned();
            let typed = crate::dialogs::resolve_path(&self.folder);
            winui::start_pick(ui.ctx(), PICK, move || {
                let mut pick = rfd::FileDialog::new().set_title(title);
                if typed.is_dir() {
                    pick = pick.set_directory(&typed);
                }
                pick.pick_folder()
            });
        }
        if let Some(dir) = winui::picked(ui.ctx(), PICK) {
            self.folder = dir.display().to_string();
        }
    }

    /// An edit with its up-down buddy (`x` edit, `spin_x` buddy), 26 px tall.
    fn spin(&mut self, ui: &mut Ui, o: Pos2, x: f32, spin_x: f32, which: &str) {
        let letters = self.letters && which != "size";
        let value = match which {
            "from" => &mut self.from,
            "to" => &mut self.to,
            _ => &mut self.size,
        };
        // One box, its arrows inside (they were a separate up-down beside it).
        let rc = r(o, x, 154.0, spin_x + 18.0 - x, 26.0);
        let id = format!("batch-{which}");
        // The wildcard size runs 1 to 10 (what expand() makes); from and to, any number.
        let (min, max) = if which == "size" {
            (1, 10)
        } else {
            (0, 999_999_999)
        };
        if !letters {
            let width = typed_width(value);
            winui::spin_box(ui, rc, value, min, max, true, &id);
            // The box writes "001" as 1 once it is left: its zeros go to the wildcard's size.
            let width = width.max(typed_width(value));
            if which != "size"
                && let Some(width) = width
            {
                self.size = width.to_string();
            }
            return;
        }
        let (_, step) = winui::spin_frame(ui, rc, true, &id, |ui, text| {
            winui::field_text(ui, text, value, true)
        });
        value.retain(|c| c.is_ascii_alphabetic());
        value.truncate(1);
        if step != 0 {
            *value = {
                let c = value.chars().next().unwrap_or('a');
                // Within the letter's own case.
                let (lo, hi) = if c.is_ascii_uppercase() {
                    (b'A', b'Z')
                } else {
                    (b'a', b'z')
                };
                let n = (c as u8 as i32 + step).clamp(lo as i32, hi as i32) as u8;
                (n as char).to_string()
            };
        }
    }
}

/// How many digits a number typed with zeros before it asks for ("001": 3), at most the wildcard
/// size's ten; none for one without.
fn typed_width(number: &str) -> Option<usize> {
    (number.len() > 1 && number.starts_with('0')).then(|| number.len().min(10))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch(address: &str) -> Batch {
        Batch {
            address: address.into(),
            ..Batch::new(false)
        }
    }

    /// "001" to "120": three digits, as typed. Only a zero before a number asks for it.
    #[test]
    fn zeros_typed_before_a_number_are_its_width() {
        assert_eq!(typed_width("001"), Some(3));
        assert_eq!(typed_width("01"), Some(2));
        assert_eq!(typed_width("00"), Some(2));
        for n in ["", "0", "1", "10", "120"] {
            assert_eq!(typed_width(n), None, "{n:?}");
        }
        assert_eq!(typed_width("000000000000001"), Some(10));
    }

    /// #661: the clipboard's address comes a frame or more after the window opens: it fills
    /// an empty box only, and only with an address DDM downloads.
    #[test]
    fn the_clipboard_fills_only_an_empty_box() {
        let mut b = batch("");
        b.fill_from_clipboard(
            " http://x/img*.jpg
",
        );
        assert_eq!(b.address, "http://x/img*.jpg");
        let mut b = batch("http://typed/*.png");
        b.fill_from_clipboard("http://x/img*.jpg");
        assert_eq!(b.address, "http://typed/*.png");
        let mut b = batch("");
        b.fill_from_clipboard("not an address");
        assert_eq!(b.address, "");
    }

    #[test]
    fn numbers_with_a_wildcard_size() {
        let mut b = batch("http://x/img*.jpg");
        b.from = "1".into();
        b.to = "100".into();
        b.size = "3".into();
        let urls = b.expand();
        assert_eq!(urls.len(), 100);
        assert_eq!(urls[0].as_str(), "http://x/img001.jpg");
        assert_eq!(urls[99].as_str(), "http://x/img100.jpg");
    }

    /// Files of several categories go to the folder the window was given, or each to its
    /// category's when it was given none (only spaces are none).
    #[test]
    fn a_folder_takes_all_of_them() {
        // Enter in the window: what it adds.
        let added = |folder: &str| {
            egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
                let key = egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::default(),
                };
                let input = egui::RawInput {
                    viewport_id: viewport.ids.this,
                    events: vec![key],
                    viewports: std::iter::once((viewport.ids.this, egui::ViewportInfo::default()))
                        .collect(),
                    screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(474.0, 421.0))),
                    ..Default::default()
                };
                let mut ui_cb = viewport.viewport_ui_cb;
                let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
                out.textures_delta.clear();
            });
            let ctx = egui::Context::default();
            ctx.set_embed_viewports(false);
            let mut b = batch("http://files.test/a*.zip");
            b.folder = folder.into();
            let mut done = None;
            for _ in 0..3 {
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                    if done.is_none()
                        && let Outcome::Done(added) = b.show(ui.ctx())
                    {
                        done = Some(added);
                    }
                });
                out.textures_delta.clear();
            }
            done.expect("Enter adds them")
        };
        let here = std::env::temp_dir().join("one place");
        let category = |name: &str| std::env::temp_dir().join(name);
        let all = added(&format!(" {} ", here.display()));
        assert_eq!(all.urls.len(), 11);
        assert_eq!(
            all.place("a.zip", || category("Compressed")),
            here.join("a.zip")
        );
        assert_eq!(all.place("b.mp3", || category("Music")), here.join("b.mp3"));
        let each = added("  ");
        assert_eq!(each.folder, None);
        assert_eq!(
            each.place("b.mp3", || category("Music")),
            category("Music").join("b.mp3")
        );
    }

    #[test]
    fn letters_and_invalid_patterns() {
        let mut b = batch("http://x/part-*.rar");
        b.letters = true;
        b.from = "a".into();
        b.to = "c".into();
        let urls: Vec<String> = b.expand().iter().map(|u| u.to_string()).collect();
        assert_eq!(
            urls,
            [
                "http://x/part-a.rar",
                "http://x/part-b.rar",
                "http://x/part-c.rar"
            ]
        );
        // Mixed case: the range keeps From's case, never the signs between the cases.
        b.from = "y".into();
        b.to = "Z".into();
        let urls: Vec<String> = b.expand().iter().map(|u| u.to_string()).collect();
        assert_eq!(urls, ["http://x/part-y.rar", "http://x/part-z.rar"]);
        b.from = "Y".into();
        b.to = "a".into();
        assert!(b.expand().is_empty(), "Y to A: nothing between the cases");
        assert!(batch("http://x/no-asterisk.jpg").expand().is_empty());
        assert!(
            batch("http://x/*/*.jpg").expand().is_empty(),
            "one asterisk only"
        );
        assert_eq!(
            batch("ftp://x/*.jpg").expand().len(),
            11,
            "ftp addresses too"
        );
    }
}
