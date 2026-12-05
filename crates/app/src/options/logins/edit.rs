//! Sites Logins → New / Edit: one site's login, by user and password or by the person's own
//! cookies (a cookies.txt file, a pasted Cookie header: `settings::SiteCookies`).

use super::*;
use crate::settings::{ImportError, SiteCookies};

/// The row of the Sites Logins list a login is: a password's (`Settings::site_logins`) or the
/// cookies' (`Settings::site_cookies`, listed after the passwords).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::options) enum LoginRow {
    Password(usize),
    Cookies(usize),
}

/// A login as edited.
#[derive(Clone, Default)]
pub(in crate::options) struct LoginEdit {
    /// The row it edits; None: a new one.
    pub(in crate::options) row: Option<LoginRow>,
    pub(in crate::options) site: String,
    pub(in crate::options) user: String,
    pub(in crate::options) pass: String,
    /// Signed in with cookies rather than a password.
    pub(in crate::options) by_cookies: bool,
    /// The pasted Cookie header.
    pub(in crate::options) header: String,
    /// The site's cookies from a cookies.txt file (that format).
    pub(in crate::options) file: String,
    /// Why the last file picked gave nothing.
    pub(in crate::options) problem: Option<ImportError>,
}

/// The file picker's key.
const PICK: &str = "options-login-cookies";

impl LoginEdit {
    /// The login of row `row` as it is now.
    pub(in crate::options) fn of(s: &Settings, row: LoginRow) -> LoginEdit {
        match row {
            LoginRow::Password(i) => {
                let (site, user, pass) = s.site_logins[i].clone();
                LoginEdit {
                    row: Some(row),
                    site,
                    user,
                    pass,
                    ..Default::default()
                }
            }
            LoginRow::Cookies(i) => {
                let c = &s.site_cookies[i];
                LoginEdit {
                    row: Some(row),
                    site: c.site.clone(),
                    by_cookies: true,
                    header: c.header.clone(),
                    file: c.file.clone(),
                    ..Default::default()
                }
            }
        }
    }

    fn entry(&self) -> SiteCookies {
        SiteCookies {
            site: self.site.trim().to_owned(),
            header: self.header.trim().to_owned(),
            file: self.file.clone(),
        }
    }

    /// A cookies.txt file picked: its cookies of the site (the site field filled from the file
    /// when empty), or why there were none.
    fn take_file(&mut self, path: &std::path::Path) {
        let text = read_cookie_file(path).unwrap_or_default();
        match SiteCookies::import(&self.site, &text) {
            Ok((site, file)) => {
                self.site = site;
                self.file = file;
                self.problem = None;
            }
            Err(e) => self.problem = Some(e),
        }
    }

    /// What the window says under the file's buttons, and in which ink.
    fn note(&self) -> (String, egui::Color32) {
        let said = match self.problem {
            // i18n: Options → Sites Logins → New login → Cookies: the file picked holds no cookie
            Some(ImportError::NoCookies) => Some(crate::i18n::t("This file has no cookies.")),
            // i18n: Options → Sites Logins → New login → Cookies: the file picked has cookies, none of them for the site typed above
            Some(ImportError::NoneForSite) => Some(crate::i18n::t(
                "None of this file's cookies are for this site.",
            )),
            None => None,
        };
        if let Some(said) = said {
            return (said.to_owned(), winui::ERROR());
        }
        let sum = self.entry().summary();
        if sum.good + sum.expired == 0 {
            return (
                // i18n: Options → Sites Logins → New login → Cookies: a note before any cookie is given
                crate::i18n::t("Your own sign-in, sent only to this site.").to_owned(),
                LIGHT_DISABLED(),
            );
        }
        // i18n: Options → Sites Logins → New login → Cookies: how many cookies DDM has for the site
        let mut text = crate::i18n::tn(sum.good as u64, "{n} cookie", "{n} cookies");
        if sum.expired > 0 {
            text.push_str(crate::regional::comma());
            // i18n: Options → Sites Logins → New login → Cookies: after the number of cookies: how many of them have expired (never sent)
            text.push_str(&crate::i18n::tn(
                sum.expired as u64,
                "{n} expired",
                "{n} expired",
            ));
        }
        if let Some(day) = sum.until.and_then(expiry_day).filter(|_| sum.good > 0) {
            text.push_str(crate::regional::comma());
            text.push_str(&crate::i18n::fmt(
                // i18n: Options → Sites Logins → New login → Cookies: after the number of cookies: the last day one of them is good for
                crate::i18n::t("until {date}"),
                &[("date", &crate::i18n::ltr(&crate::regional::short_date(day)))],
            ));
        }
        let ink = if sum.good == 0 {
            winui::ERROR()
        } else {
            LIGHT_DISABLED()
        };
        (text, ink)
    }
}

/// The day a cookie's expiry (seconds since 1970) falls on, here.
fn expiry_day(secs: u64) -> Option<chrono::NaiveDate> {
    let t = chrono::DateTime::from_timestamp(i64::try_from(secs).ok()?, 0)?;
    Some(t.with_timezone(&chrono::Local).date_naive())
}

/// A cookies.txt file's text: no more than such a file could be.
fn read_cookie_file(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(crate::settings::MAX_COOKIE_FILE)
        .read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// What the Sites Logins list shows of a site's cookies in its Password column: masked, or
/// "Expired" once every cookie has.
pub(in crate::options) fn cookies_shown(c: &SiteCookies) -> String {
    let sum = c.summary();
    if sum.good == 0 && sum.expired > 0 {
        // i18n: Options → Sites Logins: the list's Password column for a site whose cookies have all expired
        crate::i18n::t("Expired").to_owned()
    } else {
        "*".repeat(8)
    }
}

impl OptionsDialog {
    /// The New / Edit login window; Some while it stays open.
    pub(in crate::options) fn login_window(
        &mut self,
        ctx: &egui::Context,
        mut e: LoginEdit,
    ) -> Option<LoginEdit> {
        if let Some(path) = winui::picked(ctx, PICK) {
            e.take_file(&path);
        }
        let title = if e.row.is_some() {
            crate::i18n::mark("Edit login")
        } else {
            crate::i18n::mark("New login")
        };
        let out = window(
            ctx,
            "opt-login",
            title,
            [340.0, 207.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let label = |ui: &Ui, baseline: f32, text: &str| {
                    let text = crate::i18n::t(text);
                    let (rect, cut) =
                        winui::text_right(&p, o.x + 84.0, o.y + baseline, text, LIGHT_TEXT());
                    if cut {
                        winui::full_on_hover(ui, rect, ("opt-login", baseline as i32), text);
                    }
                };
                // i18n: label before a web address (site and folder)
                label(ui, 26.0, "Site/path:");
                winui::edit_light(ui, r(o, 92.0, 12.0, 236.0, 23.0), &mut e.site, true, false)
                    .on_hover_text(crate::i18n::t(
                        // i18n: Options → Sites Logins → New login: the tooltip of the site box
                        "example.com, or a folder of it: example.com/members. Cookies go to its subdomains too.",
                    ));
                // How DDM signs in: a password, or the site's cookies.
                let by_password = winui::radio_light_until(
                    ui,
                    o + vec2(92.0, 47.0),
                    !e.by_cookies,
                    // i18n: Options → Sites Logins → New login: sign in with a user name and password
                    "Password",
                    true,
                    Some(196.0),
                );
                let by_cookies = winui::radio_light_until(
                    ui,
                    o + vec2(200.0, 47.0),
                    e.by_cookies,
                    // i18n: Options → Sites Logins → New login: sign in with the site's cookies (from a cookies.txt file or a pasted Cookie header)
                    "Cookies",
                    true,
                    Some(330.0),
                )
                .on_hover_text(crate::i18n::t(
                    // i18n: Options → Sites Logins → New login: the tooltip of the Cookies choice
                    "For a site you're signed in to in your browser: its cookies, from a cookies.txt file or its Cookie header. Sent only to this site.",
                ));
                match winui::radio_keys(ui, &[by_password.clone(), by_cookies.clone()]) {
                    Some(i) => e.by_cookies = i == 1,
                    None if by_password.clicked() => e.by_cookies = false,
                    None if by_cookies.clicked() => e.by_cookies = true,
                    None => {}
                }
                let valid = !e.site.trim().is_empty();
                let valid = if e.by_cookies {
                    // i18n: Options → Sites Logins → New login → Cookies: label before the box the site's Cookie header is pasted into
                    label(ui, 88.0, "Cookie header:");
                    password(ui, r(o, 92.0, 74.0, 236.0, 23.0), &mut e.header, true);
                    // i18n: Options → Sites Logins → New login → Cookies: label before the buttons that import a cookies.txt file (a file name: not translated) and remove its cookies
                    label(ui, 119.0, "cookies.txt:");
                    let import = crate::i18n::mark("Import...");
                    let clear = crate::i18n::mark("Clear");
                    let [import_at, clear_at] = winui::button_row_from_left(
                        &p,
                        &[(import, 92.0, 73.0), (clear, 173.0, 73.0)],
                        8.0,
                        328.0,
                        236.0,
                    )[..] else {
                        unreachable!("two buttons")
                    };
                    let pick = winui::button_light(
                        ui,
                        r(o, import_at.0, 105.0, import_at.1, 21.0),
                        import,
                        ButtonKind::Normal,
                        false,
                    )
                    .on_hover_text(crate::i18n::t(
                        // i18n: Options → Sites Logins → New login → Cookies: the tooltip of Import...
                        "A cookies.txt file, as a browser add-on exports it. Only this site's cookies are kept.",
                    ));
                    if pick.clicked() {
                        // i18n: Options → Sites Logins → New login → Cookies: the title of the window that picks a cookies.txt file
                        let title = crate::i18n::t("Choose a cookies.txt file").to_owned();
                        winui::start_pick(ui.ctx(), PICK, move || {
                            rfd::FileDialog::new()
                                .set_title(title)
                                .add_filter("cookies.txt", &["txt"])
                                .add_filter("*", &["*"])
                                .pick_file()
                        });
                    }
                    let has_file = !e.file.is_empty();
                    let kind = if has_file {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    };
                    if winui::button_light(
                        ui,
                        r(o, clear_at.0, 105.0, clear_at.1, 21.0),
                        clear,
                        kind,
                        false,
                    )
                    .clicked()
                    {
                        e.file.clear();
                        e.problem = None;
                    }
                    let (note, ink) = e.note();
                    winui::paragraph(&p, o.x + 92.0, o.y + 146.0, &note, ink, o.x + 328.0, 13.0);
                    valid && (!e.header.trim().is_empty() || has_file)
                } else {
                    // i18n: noun: label before the user name
                    label(ui, 88.0, "User:");
                    winui::edit_light(ui, r(o, 92.0, 74.0, 236.0, 23.0), &mut e.user, true, false);
                    label(ui, 119.0, "Password:");
                    password(ui, r(o, 92.0, 105.0, 236.0, 23.0), &mut e.pass, true);
                    valid
                };
                ok_cancel(ui, o, 174.0, 174.0, valid)
            },
        );
        match out {
            Outcome::Open => Some(e),
            Outcome::Done(()) => {
                self.put_login(e);
                None
            }
            Outcome::Closed => None,
        }
    }

    /// A login as OK'd: in its row's place when it is still the same kind, else added to its
    /// kind's list (the row it was taken out of the other).
    pub(in crate::options) fn put_login(&mut self, e: LoginEdit) {
        let site = e.site.trim().to_owned();
        let cookies = e.entry();
        match (e.row, e.by_cookies) {
            (Some(LoginRow::Password(i)), false) => self.s.site_logins[i] = (site, e.user, e.pass),
            (Some(LoginRow::Cookies(i)), true) => self.s.site_cookies[i] = cookies,
            (row, by_cookies) => {
                match row {
                    Some(LoginRow::Password(i)) => {
                        self.s.site_logins.remove(i);
                    }
                    Some(LoginRow::Cookies(i)) => {
                        self.s.site_cookies.remove(i);
                    }
                    None => {}
                }
                if by_cookies {
                    self.s.site_cookies.push(cookies);
                } else {
                    self.s.site_logins.push((site, e.user, e.pass));
                }
                self.login_rows.selected = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialog() -> OptionsDialog {
        let s = Settings {
            site_logins: vec![("a.test".into(), "me".into(), "pw".into())],
            site_cookies: vec![SiteCookies {
                site: "b.test".into(),
                header: "sid=1".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        OptionsDialog::new(&s, std::path::Path::new("."), Vec::new())
    }

    #[test]
    fn a_login_moves_between_password_and_cookies() {
        let mut d = dialog();
        // The password's row taken over by cookies: out of the passwords, into the cookies.
        let mut e = LoginEdit::of(&d.s, LoginRow::Password(0));
        e.by_cookies = true;
        e.header = " k=v ".into();
        d.put_login(e);
        assert!(d.s.site_logins.is_empty());
        assert_eq!(d.s.site_cookies.len(), 2);
        assert_eq!(
            (
                d.s.site_cookies[1].site.as_str(),
                d.s.site_cookies[1].header.as_str()
            ),
            ("a.test", "k=v")
        );
        // Edited in place.
        let mut e = LoginEdit::of(&d.s, LoginRow::Cookies(0));
        e.header = "sid=2".into();
        d.put_login(e);
        assert_eq!(d.s.site_cookies[0].header, "sid=2");
        // A new password login.
        d.put_login(LoginEdit {
            site: "c.test".into(),
            user: "u".into(),
            pass: "p".into(),
            ..Default::default()
        });
        assert_eq!(d.s.site_logins, [("c.test".into(), "u".into(), "p".into())]);
    }

    #[test]
    fn a_picked_file_keeps_the_sites_cookies_or_says_why_not() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("cookies.txt");
        std::fs::write(
            &file,
            "# Netscape HTTP Cookie File\r\n.b.test\tTRUE\t/\tTRUE\t0\tsid\tv\r\n.other.test\tTRUE\t/\tFALSE\t0\to\t1\r\n",
        )
        .unwrap();
        let mut e = LoginEdit {
            by_cookies: true,
            ..Default::default()
        };
        e.take_file(&file);
        assert_eq!(e.site, "b.test");
        assert!(e.file.contains("sid") && !e.file.contains("other"));
        assert_eq!(e.note().0, "1 cookie");
        e.site = "nope.test".into();
        e.take_file(&file);
        assert_eq!(e.problem, Some(ImportError::NoneForSite));
        assert_eq!(e.note().1, winui::ERROR());
        let none = dir.path().join("none.txt");
        std::fs::write(&none, "hello").unwrap();
        e.take_file(&none);
        assert_eq!(e.problem, Some(ImportError::NoCookies));
        let expired = SiteCookies {
            site: "b.test".into(),
            file: ".b.test\tTRUE\t/\tFALSE\t1000\tsid\tv\n".into(),
            ..Default::default()
        };
        assert_eq!(cookies_shown(&expired), "Expired");
        assert_eq!(cookies_shown(&d_cookies()), "********");
    }

    fn d_cookies() -> SiteCookies {
        SiteCookies {
            site: "b.test".into(),
            header: "sid=1".into(),
            ..Default::default()
        }
    }
}
