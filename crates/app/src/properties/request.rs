//! File Properties → Request...: what DDM asks a download's server with, to change while it isn't
//! running: its User-Agent, cookies and headers, and the file's other addresses (mirrors).

use super::*;
use crate::model::OwnRequest;

/// The window's size.
const SIZE: [f32; 2] = [470.0, 352.0];
/// Other addresses a file can have: each is asked and compared as the download runs.
const MIRRORS_MOST: usize = 32;

/// The request as edited in its window, and as it was before.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Edit {
    user_agent: String,
    cookies: String,
    headers: String,
    mirrors: String,
}

/// What OK changes of a download's request.
#[derive(Debug, PartialEq)]
pub struct RequestChanges {
    /// A User-Agent of its own (empty: as every other download); None: as it was.
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub headers: String,
    pub mirrors: Vec<url::Url>,
}

impl RequestChanges {
    /// Into download `item`.
    pub fn apply(self, item: &mut Item) {
        if let Some(agent) = self.user_agent {
            // The browser's is replaced too: emptied, the download goes as DDM's own do.
            item.context.user_agent = None;
            item.request.user_agent = agent;
        }
        item.context.cookies = self.cookies;
        item.request.headers = self.headers;
        item.mirrors = self.mirrors;
    }
}

/// The addresses typed one on a line; or the first line (from 1) that isn't one a file can come
/// from beside the main one.
fn read_mirrors(text: &str) -> Result<Vec<url::Url>, usize> {
    let mut out: Vec<url::Url> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let url = url::Url::parse(line).ok();
        let url = url.filter(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some());
        let url = url.filter(|_| out.len() < MIRRORS_MOST).ok_or(i + 1)?;
        if !out.contains(&url) {
            out.push(url);
        }
    }
    Ok(out)
}

impl Edit {
    pub(super) fn from(item: &Item) -> Edit {
        let OwnRequest {
            user_agent,
            headers,
        } = item.request.clone();
        let browser = item.context.user_agent.clone().unwrap_or_default();
        Edit {
            user_agent: if user_agent.is_empty() {
                browser
            } else {
                user_agent
            },
            cookies: item.context.cookies.clone().unwrap_or_default(),
            headers,
            mirrors: item
                .mirrors
                .iter()
                .map(url::Url::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }

    /// What to say of a box that can't be read (None: all can).
    fn wrong(&self) -> Option<String> {
        if let Err(line) = crate::settings::read_headers(&self.headers) {
            return Some(crate::options::not_a_header(line));
        }
        if reqwest::header::HeaderValue::from_str(self.cookies.trim()).is_err() {
            // i18n: File Properties → Request...: the cookies typed can't be sent; name=value is how a cookie is written
            return Some(
                crate::i18n::t("The cookies must be on one line (name=value; ...)").into(),
            );
        }
        let line = read_mirrors(&self.mirrors).err()?;
        Some(crate::i18n::fmt(
            // i18n: File Properties → Request...: under the box with the file's other addresses: its line {n} can't be used
            crate::i18n::t("Address {n} must be an http(s) address, {most} at most"),
            &[
                ("n", &crate::i18n::integer(line as u64)),
                ("most", &crate::i18n::integer(MIRRORS_MOST as u64)),
            ],
        ))
    }

    /// What it changes of `item`; None when nothing.
    pub(super) fn changes(&self, item: &Item) -> Option<RequestChanges> {
        let before = Edit::from(item);
        if *self == before {
            return None;
        }
        let agent = self.user_agent.trim();
        let cookies = self.cookies.trim();
        Some(RequestChanges {
            user_agent: (agent != before.user_agent).then(|| agent.to_owned()),
            cookies: (!cookies.is_empty()).then(|| cookies.to_owned()),
            headers: self.headers.trim().to_owned(),
            mirrors: read_mirrors(&self.mirrors).unwrap_or_default(),
        })
    }
}

/// Whether `item`'s request is one the window can change: a file asked from its server by DDM
/// itself (a video, a torrent, a gallery and a phone's file have their own ways).
pub(super) fn editable(item: &Item) -> bool {
    item.video.is_none()
        && item.torrent.is_none()
        && item.ed2k.is_none()
        && item.gallery.is_none()
        && item.remote.is_none()
        && matches!(item.url.scheme(), "http" | "https")
}

/// The window over File Properties of download `id`, `e` as edited.
pub(super) fn show(ctx: &egui::Context, id: u64, e: &mut Edit) -> Outcome<()> {
    window(
        ctx,
        &format!("properties-request-{id}"),
        // i18n: window title: what DDM asks a download's server with (User-Agent, cookies, headers)
        "Download's request",
        SIZE,
        false,
        LIGHT_BG(),
        |ui, o| body(ui, o, e),
    )
}

fn body(ui: &mut Ui, o: Pos2, e: &mut Edit) -> Outcome<()> {
    let p = ui.painter().clone();
    let right = |y: f32, s: &str| winui::text_right(&p, o.x + 92.0, o.y + y, s, LIGHT_TEXT());
    let over = |y: f32, s: &str| text(&p, o.x + 14.0, o.y + y, s, LIGHT_TEXT());
    right(27.0, "User-Agent:");
    let rc = r(o, 100.0, 12.0, 356.0, 23.0);
    winui::edit_light(ui, rc, &mut e.user_agent, true, false);
    // i18n: noun, plural: label before the cookies sent with a download's request
    right(57.0, crate::i18n::t("Cookies:"));
    let rc = r(o, 100.0, 42.0, 356.0, 23.0);
    winui::edit_light(ui, rc, &mut e.cookies, true, false);
    // i18n: File Properties → Request...: over a box with HTTP headers, one on a line; "Name: value" is how a header is written
    over(
        87.0,
        crate::i18n::t("Other headers, one on a line (Name: value):"),
    );
    let rc = r(o, 14.0, 93.0, 442.0, 70.0);
    winui::multiline_light(ui, rc, &mut e.headers, "props-request-headers", true);
    // i18n: File Properties → Request...: over a box with other web addresses of the very same file (mirrors); DDM compares them and downloads parts from each
    over(
        185.0,
        crate::i18n::t("Other addresses of the same file, one on a line:"),
    );
    let rc = r(o, 14.0, 191.0, 442.0, 84.0);
    winui::multiline_light(ui, rc, &mut e.mirrors, "props-request-mirrors", true);
    let wrong = e.wrong();
    let (said, ink) = match &wrong {
        Some(w) => (w.as_str(), winui::ERROR()),
        None => (
            // i18n: File Properties → Request...: under its boxes
            crate::i18n::t("Cookies and headers are kept until DDM is closed."),
            winui::LIGHT_DISABLED(),
        ),
    };
    let x = o.x + 14.0;
    winui::fit(
        ui,
        &p,
        x,
        o.y + 295.0,
        said,
        ink,
        o.x + 456.0,
        "props-request-said",
    );
    crate::options::ok_cancel(ui, o, 301.0, 317.0, wrong.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> Item {
        let url = url::Url::parse("https://files.test/a.iso").unwrap();
        Item::new(1, url, "a.iso".into(), crate::model::Category::General)
    }

    #[test]
    fn a_request_is_changed_and_goes_back() {
        let mut it = item();
        it.context.user_agent = Some("Browser/1".into());
        it.context.cookies = Some("a=1".into());
        let mut e = Edit::from(&it);
        assert_eq!(
            (e.user_agent.as_str(), e.cookies.as_str()),
            ("Browser/1", "a=1")
        );
        assert_eq!(e.changes(&it), None);
        // Only the cookies: the browser's User-Agent stays the browser's.
        e.cookies = " a=2 ".into();
        let c = e.changes(&it).unwrap();
        assert_eq!(c.user_agent, None);
        c.apply(&mut it);
        assert_eq!(it.context.cookies.as_deref(), Some("a=2"));
        assert_eq!(it.context.user_agent.as_deref(), Some("Browser/1"));
        assert!(it.request.plain());
        // A User-Agent of its own, headers and other addresses.
        let mut e = Edit::from(&it);
        e.user_agent = "Own/1".into();
        e.headers = "X-Key: 1".into();
        e.mirrors = "https://b.test/a.iso\n\nhttps://b.test/a.iso\nhttp://c.test/a.iso".into();
        assert_eq!(e.wrong(), None);
        e.changes(&it).unwrap().apply(&mut it);
        assert_eq!(it.request.user_agent, "Own/1");
        assert_eq!(it.mirrors.len(), 2, "the same one once");
        // Emptied: as every other download, not the browser's again.
        let mut e = Edit::from(&it);
        e.user_agent.clear();
        e.changes(&it).unwrap().apply(&mut it);
        assert_eq!(
            (it.request.user_agent.as_str(), it.context.user_agent),
            ("", None)
        );
    }

    #[test]
    fn what_cant_be_sent_is_said() {
        assert_eq!(read_mirrors("https://a.test/f\nftp://a.test/f"), Err(2));
        assert_eq!(read_mirrors("not an address"), Err(1));
        let many = "https://a.test/f?".to_owned();
        let many: Vec<String> = (0..=MIRRORS_MOST).map(|i| format!("{many}{i}")).collect();
        assert_eq!(read_mirrors(&many.join("\n")), Err(MIRRORS_MOST + 1));
        let wrong = |e: Edit| e.wrong().is_some();
        assert!(wrong(Edit {
            cookies: "a=1\nb=2".into(),
            ..Edit::default()
        }));
        assert!(wrong(Edit {
            headers: "Range: bytes=0-".into(),
            ..Edit::default()
        }));
        assert!(!wrong(Edit::default()));
        let mut it = item();
        assert!(editable(&it));
        it.url = url::Url::parse("ftp://files.test/a.iso").unwrap();
        assert!(!editable(&it));
    }
}
