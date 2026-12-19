//! An address that answers with a web page: the files it links to, read from it and given to Link
//! grabber to choose from, where a ZIP archive has its Preview.

use mdm_sitegrab::extract::{LinkKind, html_links, resolve};
use reqwest::header;

use super::*;
use crate::grabber::Kind;
use crate::transfer::Imported;

/// How much of a page is read, and how long reading it may take.
const PAGE_MAX: usize = 4 * 1024 * 1024;
const WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The page's links, once asked for.
pub(in crate::dialogs) enum PageFiles {
    Reading(Asking<Result<Vec<Imported>, String>>),
    /// It links to nothing to download.
    Nothing,
    /// It couldn't be read, and why.
    Failed(String),
}

/// Whether a look-up's file name is a web page's: the server's type put it there.
fn page_name(name: &str) -> bool {
    let ext = Path::new(name).extension().and_then(|e| e.to_str());
    ext.is_some_and(|e| {
        ["htm", "html", "shtml", "xhtml"]
            .iter()
            .any(|p| e.eq_ignore_ascii_case(p))
    })
}

/// The links of `html`, the page at `page`, in its order and each once: where its links go (Link
/// grabber asks those that name no file what they are, and hides the pages among them), and the
/// pictures, videos and songs it shows, but not what it is made of (its styles, scripts, fonts).
fn links(html: &str, page: &Url) -> Vec<Url> {
    let found = html_links(html);
    let base = (found.base.as_deref())
        .and_then(|b| page.join(b).ok())
        .unwrap_or_else(|| page.clone());
    let mut here = page.clone();
    here.set_fragment(None);
    let mut seen = std::collections::HashSet::new();
    (found.links.iter())
        .filter_map(|link| {
            let magnet = link.href.get(..8);
            let url = if magnet.is_some_and(|m| m.eq_ignore_ascii_case("magnet:?")) {
                Url::parse(&link.href).ok()?
            } else {
                resolve(&base, &link.href)?
            };
            let wanted = match link.kind {
                LinkKind::Page => url != here,
                LinkKind::Resource => {
                    let name = mdm_engine::naming::file_name(None, &url);
                    matches!(Kind::of(&name), Kind::Video | Kind::Audio | Kind::Image)
                        && !name.to_ascii_lowercase().ends_with(".ico")
                }
                LinkKind::Style => false,
            };
            (wanted && seen.insert(url.to_string())).then_some(url)
        })
        .collect()
}

/// The page read as the download would ask for it (`request`), and its links as Link grabber
/// takes them: the page their referrer, the browser's cookies (`context`) only to its own site.
async fn read(
    url: Url,
    request: crate::app::RequestParts,
    context: mdm_ipc::Command,
) -> Result<Vec<Imported>, String> {
    let net = |e: reqwest::Error| crate::errors::describe(&mdm_engine::Error::from(e));
    let crate::app::RequestParts { mut headers, opts } = request;
    let client = mdm_engine::http_client(&opts, &url).map_err(|e| crate::errors::describe(&e))?;
    if let Some(jar) = &opts.cookies {
        jar.attach(&mut headers, &url);
    }
    if let Ok(agent) = header::HeaderValue::from_str(&opts.user_agent) {
        headers.insert(header::USER_AGENT, agent);
    }
    let accept = header::HeaderValue::from_static("text/html,application/xhtml+xml,*/*;q=0.8");
    headers.insert(header::ACCEPT, accept);
    let asked = client.get(url).headers(headers).timeout(WAIT);
    let mut answer = asked.send().await.map_err(net)?;
    if !answer.status().is_success() {
        let status = mdm_engine::Error::Status(answer.status());
        return Err(crate::errors::describe(&status));
    }
    let page = answer.url().clone();
    let mut html = Vec::new();
    while html.len() < PAGE_MAX
        && let Some(chunk) = answer.chunk().await.map_err(net)?
    {
        html.extend_from_slice(&chunk);
    }
    let found = links(&String::from_utf8_lossy(&html), &page);
    tracing::info!("Download File Info: {} link(s) on the page", found.len());
    Ok(found
        .into_iter()
        .map(|url| Imported {
            referer: Some(page.to_string()),
            cookies: (context.cookies.clone()).filter(|_| crate::refresh::same_site(&url, &page)),
            user_agent: context.user_agent.clone(),
            private: context.private,
            url: url.into(),
            ..Default::default()
        })
        .collect())
}

impl FileInfo {
    /// The address answered with a web page (a form's answer can't be asked for again).
    pub(super) fn is_page(&self) -> bool {
        let found = matches!(&self.info, Some(Ok(pi)) if page_name(&pi.file_name));
        found && self.context.post.is_none() && matches!(self.url.scheme(), "http" | "https")
    }

    /// "Files..." pressed: the page read beside the window.
    pub(super) fn read_page(&mut self, ctx: &egui::Context) {
        let ask = read(self.url.clone(), self.request.clone(), self.context.clone());
        self.page = Some(PageFiles::Reading(Asking::start(&self.rt, ctx, ask)));
    }

    /// Its links have come: the app shows them in Link grabber in place of this window
    /// (`page_links`).
    pub(super) fn follow_page(&mut self) -> bool {
        let Some(PageFiles::Reading(asking)) = &self.page else {
            return false;
        };
        match asking.take() {
            Some(Ok(found)) if !found.is_empty() => {
                self.page = None;
                self.page_links = Some(found);
                return true;
            }
            Some(Ok(_)) => self.page = Some(PageFiles::Nothing),
            Some(Err(why)) => self.page = Some(PageFiles::Failed(why)),
            None => {}
        }
        false
    }

    /// Where the size goes, for a page: what it is, or how reading it went, and the whole of it
    /// for the mouse.
    pub(super) fn page_line(&self) -> (String, Option<String>) {
        use crate::i18n::t;
        let (line, whole) = match &self.page {
            None => {
                // i18n: Download File Info, where the size goes: the address is a web page, not a file (short: the column is about 90 pixels wide)
                (t("Web page"), None)
            }
            Some(PageFiles::Reading(_)) => (t("Reading..."), None),
            Some(PageFiles::Nothing) => {
                // i18n: Download File Info, where the size goes: the web page was read and links to no files (short: about 90 pixels)
                let line = t("No files");
                // i18n: Download File Info: tooltip over "No files"
                (line, Some(t("This page has no links to files.").to_owned()))
            }
            Some(PageFiles::Failed(why)) => (t("Error"), Some(why.clone())),
        };
        (line.to_owned(), whole)
    }

    /// The button under it, where a ZIP archive has Preview.
    pub(super) fn page_button(&mut self, ui: &mut egui::Ui, rc: egui::Rect) {
        let reading = matches!(self.page, Some(PageFiles::Reading(_)));
        let kind = if reading {
            ButtonKind::Disabled
        } else {
            ButtonKind::Normal
        };
        // i18n: Download File Info, for a web page's address: button under "Web page": shows the files the page links to (short: about 88 pixels wide)
        let label = "Files...";
        let resp = winui::button(ui, rc, label, kind, false, Some(0));
        // i18n: Download File Info: why Files... is greyed
        let why = crate::i18n::mark("Reading the page");
        let resp = winui::why_disabled(resp, reading, why);
        if reading {
            return;
        }
        let resp = resp.on_hover_text(crate::i18n::t(
            // i18n: Download File Info: tooltip of Files...; "Link grabber" is the window that lists links to choose from
            "This address is a web page. See the files it links to in Link grabber, and choose which ones to download.",
        ));
        if resp.clicked() {
            self.read_page(ui.ctx());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_told_by_its_name() {
        for name in ["index.html", "Downloads.HTM", "a.xhtml"] {
            assert!(page_name(name), "{name}");
        }
        for name in ["a.zip", "html", "page.html.zip", ""] {
            assert!(!page_name(name), "{name}");
        }
    }

    /// What a page links to and shows, each once, in its order: not itself, its parts, a mail
    /// address or a script; a `<base>` is followed.
    #[test]
    fn a_pages_links_without_its_own_parts() {
        let page = Url::parse("https://site.test/downloads/#top").unwrap();
        let html = r##"<link rel=stylesheet href="style.css"><link rel=icon href="/favicon.ico">
            <script src="/app.js"></script>
            <a href="#news">News</a> <a href="./">Here</a>
            <a href="Big%20Pack.zip?token=1">Pack</a> <a href="Big%20Pack.zip?token=1#x">again</a>
            <a href="/get.php?id=7">Seven</a> <a href="about.html">About</a>
            <a href="mailto:me@site.test">Mail</a> <a href="javascript:go()">Go</a>
            <a href="magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567">Torrent</a>
            <img src="//cdn.test/photo.jpg"><video src="clip.mp4"></video>"##;
        let found: Vec<String> = links(html, &page).into_iter().map(String::from).collect();
        assert_eq!(
            found,
            [
                "https://site.test/downloads/Big%20Pack.zip?token=1",
                "https://site.test/get.php?id=7",
                "https://site.test/downloads/about.html",
                "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
                "https://cdn.test/photo.jpg",
                "https://site.test/downloads/clip.mp4",
            ]
        );
        let moved = r#"<base href="https://files.test/pub/"><a href="a.zip">A</a>"#;
        assert_eq!(
            links(moved, &page)[0].as_str(),
            "https://files.test/pub/a.zip"
        );
    }

    /// A real page read over the network: the page is the links' referrer, and the browser's
    /// cookies go to its own site's links only.
    #[tokio::test]
    async fn a_page_is_read_for_its_files() {
        let lab = mdm_labserver::LabServer::start(Default::default())
            .await
            .unwrap();
        let page = Url::parse(&lab.url("/site/")).unwrap();
        let request = crate::app::RequestParts {
            headers: Default::default(),
            opts: Default::default(),
        };
        let context = mdm_ipc::Command {
            cookies: Some("a=1".into()),
            ..Default::default()
        };
        let found = read(page.clone(), request.clone(), context.clone())
            .await
            .unwrap();
        let of = |part: &str| found.iter().find(|i| i.url.contains(part));
        let bundle = of("bundle.zip").expect("the download whose address names no file");
        assert_eq!(bundle.referer.as_deref(), Some(page.as_str()));
        assert_eq!(bundle.cookies.as_deref(), Some("a=1"));
        assert_eq!(of("other.test").unwrap().cookies, None);
        assert!(of("photos/a.jpg").is_some());
        assert!(of("style.css").is_none() && of("favicon").is_none());
        let missing = Url::parse(&lab.url("/site/missing.html")).unwrap();
        assert!(read(missing, request, context).await.is_err());
    }
}
