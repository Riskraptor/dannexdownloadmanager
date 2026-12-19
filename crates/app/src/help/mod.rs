//! The Help menu (D-020): the user guide and the home page on the website (docs/ made into
//! pages, in the interface language), problem reports on GitHub (pre-filled), update checks
//! against GitHub Releases ([`check`]: on demand, at every start and once a day while running)
//! and their window ([`panel`]), About, Keyboard shortcuts and Tell a friend ([`about`]).

mod about;
mod check;
mod marks;
mod panel;
mod tries;

pub use about::{About, Shortcuts, TellFriend};
pub use check::{Found, Slot, check, newer};
pub use panel::Updates;

/// The repository: problem reports, releases, source, licences.
pub const REPO: &str = "https://github.com/Riskraptor/dannexdownloadmanager";
/// Dannex's donation page (GitHub Sponsors): Help → Support DDM, About's and Options' links.
pub const SPONSORS: &str = "https://github.com/sponsors/Riskraptor";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const COMMIT: &str = env!("MDM_COMMIT");
/// While DDM runs, the automatic check comes again this often (it also checks at every start).
pub const CHECK_EVERY: i64 = 24 * 3600;
/// An automatic check that got no answer (a laptop woken before its Wi-Fi) comes again after this
/// long, not a day later.
pub const CHECK_AGAIN: i64 = 30 * 60;
/// The check at start waits this long (the window, the list and the downloads first).
pub const CHECK_AFTER_START: std::time::Duration = std::time::Duration::from_secs(5);

/// The official website: the home page and the user guide, docs/*.md made into pages by
/// tools/website/build.py. GitHub (REPO) keeps what is GitHub's: issues, releases, the source.
pub const SITE: &str = "https://dannex.kavangi.co.ke";

/// The website's languages besides English, its folders (`/de/help/`): tools/website/sitei18n.py's
/// LANGS, which a test keeps this list equal to. English is at the root.
const SITE_LANGS: &[&str] = &[
    "es", "pt-br", "pt", "fr", "de", "ru", "ar", "zh-hans", "ja", "ko", "tr", "it", "id", "vi",
    "hi", "fa", "pl", "uk", "nl", "th", "bn",
];

/// The website's folder for the interface language `code` (a catalog's code: `de`, `pt-br`,
/// `es-mx`…): the language itself, else its base language (`es-mx` reads `/es/`, `fr-ca`
/// `/fr/`), else none, English. `zh-hant` stays English: the site has Simplified Chinese only.
fn site_lang(code: &str) -> Option<&'static str> {
    let code = code.to_ascii_lowercase();
    let base = code.split(['-', '_']).next().unwrap_or_default();
    SITE_LANGS
        .iter()
        .find(|l| **l == code)
        .or_else(|| SITE_LANGS.iter().find(|l| **l == base))
        .copied()
}

/// Whether the website (SITE) is online: it is, since 2026-11-22 (PUBLISHING.md, "The website").
/// Off, the user guide opens on GitHub, which shows docs/*.md as pages (in English), and the home
/// page is the repository.
pub const SITE_LIVE: bool = true;

/// The user guide on GitHub: docs/<page>.md as GitHub shows it.
pub const DOCS: &str = "https://github.com/Riskraptor/dannexdownloadmanager/blob/main/docs/";

/// Where a user guide page opens, in the language `lang` (an interface language code): the
/// website's page ([`site_url`]) once it is online, else the page on GitHub ([`github_url`]).
/// `doc` is the page's file in docs/ with an optional section (`"video.md"`,
/// `"README.md#tutorials"`; the guide's contents are README.md), `""` the home page.
pub fn page_url(doc: &str, lang: &str) -> String {
    if SITE_LIVE {
        site_url(doc, lang)
    } else {
        github_url(doc)
    }
}

/// The home page: the website once it is online, else the repository.
pub fn home() -> &'static str {
    if SITE_LIVE { SITE } else { REPO }
}

/// A user guide page on GitHub: docs/<page>.md (its headings' anchors are GitHub's, as the
/// site's: the heading in lower case, spaces as hyphens), `""` the repository's home.
pub fn github_url(doc: &str) -> String {
    let (file, anchor) = doc.split_once('#').unwrap_or((doc, ""));
    if file.is_empty() {
        REPO.to_owned()
    } else if anchor.is_empty() {
        format!("{DOCS}{file}")
    } else {
        format!("{DOCS}{file}#{anchor}")
    }
}

/// The website's address of a user guide page in the language `lang`. The mapping is
/// build.py's: docs/README.md is /help/, docs/<page>.md /help/<page>.html.
pub fn site_url(doc: &str, lang: &str) -> String {
    let (file, anchor) = match doc.split_once('#') {
        Some((file, anchor)) => (file, format!("#{anchor}")),
        None => (doc, String::new()),
    };
    let path = match file {
        "" => "/".to_owned(),
        "README.md" => "/help/".to_owned(),
        page => format!("/help/{}.html", page.strip_suffix(".md").unwrap_or(page)),
    };
    let folder = site_lang(lang).map(|l| format!("/{l}")).unwrap_or_default();
    format!("{SITE}{folder}{path}{anchor}")
}

/// Open a page of the user guide on the website, in the interface language when the site has
/// it (`doc` as page_url takes it: `"video.md"`, `"README.md#tutorials"`, `""` the home page).
/// Never in an off-screen test run (MDM_OFFSCREEN), whose clicks come from scripts, not from a
/// person at the browser.
pub fn open_page(doc: &str) {
    if !crate::offscreen() {
        crate::launch::open(page_url(doc, crate::i18n::code()));
    }
}

/// Help → Support DDM, and About's and Options' links: Dannex's donation page, in the browser.
/// Asked for only, never in an off-screen test run.
pub fn sponsor() {
    if !crate::offscreen() {
        crate::launch::open(SPONSORS);
    }
}

/// A new GitHub issue on the Bug report form (.github/ISSUE_TEMPLATE/bug.yml), filled with
/// what DDM knows: its version, the system and its version, how it was installed, the
/// language. The parameters are the form's field ids (all text fields: GitHub's page drops a
/// dropdown's value from the address).
pub fn report_problem() {
    // On a thread of its own: the fields ask the system (macOS: `sw_vers`), which the window's
    // thread doesn't wait for (#222).
    let _ = std::thread::Builder::new()
        .name("report-problem".into())
        .spawn(|| {
            let enc =
                |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
            let url = report_fields().iter().fold(
                format!("{REPO}/issues/new?template=bug.yml"),
                |url, (k, v)| format!("{url}&{k}={}", enc(v)),
            );
            if let Err(e) = crate::launch::open_now(url) {
                tracing::warn!("report a problem: the form: {e}");
            }
        });
}

/// The Bug report form's fields DDM fills in: (field id, value).
fn report_fields() -> Vec<(&'static str, String)> {
    #[cfg(windows)]
    let os_version = crate::win32::windows_version();
    #[cfg(unix)]
    let os_version = crate::unix::os_version();
    let os = if cfg!(windows) {
        if os_version.contains("Windows 10") {
            "Windows 10"
        } else {
            "Windows 11"
        }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "macOS (Apple Silicon)"
        } else {
            "macOS (Intel)"
        }
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Other"
    };
    let mut fields = vec![
        ("os", os.to_owned()),
        ("os-version", os_version),
        ("version", format!("{VERSION} ({COMMIT})")),
        ("language", crate::i18n::code().to_owned()),
    ];
    fields.push((
        "install",
        mdm_tools::update::Install::detect().label().to_owned(),
    ));
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_fills_fields_the_bug_form_has() {
        let form = include_str!("../../../../.github/ISSUE_TEMPLATE/bug.yml").replace("\r\n", "\n");
        let has = |line: String| form.contains(&format!("{line}\n"));
        let fields = report_fields();
        for (id, _) in &fields {
            assert!(has(format!("id: {id}")), "no field {id} in bug.yml");
            // Filled as text: GitHub's page put a dropdown's value from the address back to none.
            let field = form
                .split(&format!(
                    "id: {id}
"
                ))
                .next()
                .unwrap();
            assert!(
                field.ends_with(
                    "- type: input
    "
                ),
                "{id} isn't a text field"
            );
        }
        assert!(fields.iter().any(|(id, _)| *id == "install"));
        // Every value Install::label() and report_fields() can give, on any system, is one the
        // field's description names.
        let named = |v: &str| {
            [format!("{v}, "), format!("{v} or "), format!(" or {v}.")]
                .iter()
                .any(|s| form.contains(s.as_str()))
        };
        for install in mdm_tools::update::Install::ALL {
            assert!(named(install.label()), "{}", install.label());
        }
        for option in [
            "Windows 11",
            "Windows 10",
            "macOS (Apple Silicon)",
            "macOS (Intel)",
            "Linux",
            "Other",
        ] {
            assert!(named(option), "{option}");
        }
    }

    #[test]
    fn help_pages_open_on_github_until_the_site_is_online() {
        assert_eq!(github_url(""), REPO);
        assert_eq!(
            github_url("video.md"),
            "https://github.com/Riskraptor/dannexdownloadmanager/blob/main/docs/video.md"
        );
        assert_eq!(
            github_url("README.md#tutorials"),
            "https://github.com/Riskraptor/dannexdownloadmanager/blob/main/docs/README.md#tutorials"
        );
        // With the site off (PUBLISHING.md), every link goes to GitHub; on, to the site.
        if SITE_LIVE {
            assert_eq!(page_url("video.md", "de"), site_url("video.md", "de"));
            assert_eq!(home(), SITE);
        } else {
            assert_eq!(page_url("video.md", "de"), github_url("video.md"));
            assert_eq!(page_url("", "de"), REPO);
            assert_eq!(home(), REPO);
        }
    }

    #[test]
    fn help_pages_are_the_websites_in_the_interface_language() {
        let at = |doc, lang| site_url(doc, lang);
        assert_eq!(at("README.md", "en"), "https://dannex.kavangi.co.ke/help/");
        assert_eq!(
            at("README.md#tutorials", "en"),
            "https://dannex.kavangi.co.ke/help/#tutorials"
        );
        assert_eq!(
            at("video.md", "de"),
            "https://dannex.kavangi.co.ke/de/help/video.html"
        );
        assert_eq!(
            at("queues-and-scheduler.md#the-scheduler-window", "ar"),
            "https://dannex.kavangi.co.ke/ar/help/queues-and-scheduler.html#the-scheduler-window"
        );
        assert_eq!(at("", "fr"), "https://dannex.kavangi.co.ke/fr/");
        assert_eq!(at("", "en"), "https://dannex.kavangi.co.ke/");
        // The site's folders: its own codes, a region read as its language, else English.
        for (lang, folder) in [
            ("pt-br", "/pt-br"),
            ("pt", "/pt"),
            ("zh-hans", "/zh-hans"),
            ("es-mx", "/es"),
            ("fr-ca", "/fr"),
            ("zh-hant", ""),
            ("sv", ""),
            ("ca-es-valencia", ""),
            ("he", ""),
            ("", ""),
        ] {
            assert_eq!(
                at("options.md", lang),
                format!("https://dannex.kavangi.co.ke{folder}/help/options.html"),
                "{lang}"
            );
        }
    }

    /// The repository's root.
    fn root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn the_site_languages_are_the_websites() {
        // tools/website/sitei18n.py: `LANGS = [` then one `("code", …),` per language.
        let py = std::fs::read_to_string(root().join("tools/website/sitei18n.py")).unwrap();
        let list = py.split("\nLANGS = [").nth(1).unwrap();
        let codes: Vec<&str> = list
            .split("\n]")
            .next()
            .unwrap()
            .lines()
            .filter_map(|l| l.trim().strip_prefix("(\"")?.split('"').next())
            .collect();
        assert_eq!(codes, SITE_LANGS);
    }

    /// Every user guide page the program links to (`doc` as page_url takes it): the literal
    /// pages given to open_page and the Help menu (`Cmd::HelpPage`) in the app's source, the
    /// extension window's tutorial and help sections, and every website help address written in
    /// a crate or in the browser extension.
    fn linked_docs() -> Vec<String> {
        let mut docs = vec![mdm_ipc::extension::GUIDE_DOC.to_owned()];
        // The sections Options' Test browser integration opens (its checks' and its rows').
        for why in [
            "options",
            "not-installed",
            "blocked",
            "extension-behind",
            "two-copies",
        ] {
            docs.push(mdm_ipc::extension::help_doc(why));
        }
        let calls = regex::Regex::new(r#"(?:open_page|HelpPage)\(\s*"([^"]+)""#).unwrap();
        let site =
            regex::Regex::new(r"https://dannexdownloadmanager\.com/help/([\w.-]*)(#[\w-]+)?")
                .unwrap();
        let mut files = vec![];
        let mut dirs = vec![root().join("crates"), root().join("extension")];
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|x| x == "rs" || x == "js") {
                    files.push(path);
                }
            }
        }
        let app = root().join("crates").join("app");
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            if f.starts_with(&app) {
                docs.extend(calls.captures_iter(&text).map(|c| c[1].to_owned()));
            }
            for c in site.captures_iter(&text) {
                let page = match &c[1] {
                    "" => "README.md".to_owned(),
                    p => format!("{}.md", p.strip_suffix(".html").unwrap_or(p)),
                };
                docs.push(format!("{page}{}", c.get(2).map_or("", |a| a.as_str())));
            }
        }
        docs.sort();
        docs.dedup();
        docs
    }

    /// A heading's section id as the website's Markdown (Python-Markdown's toc) makes it: its
    /// own `{#id}`, else its text in lower case, letters, digits, `_` and `-` kept, spaces `-`.
    fn heading_id(line: &str) -> Option<String> {
        let text = line.trim_start_matches('#');
        if text.len() == line.len() || !text.starts_with(' ') {
            return None;
        }
        if let Some((_, id)) = text.split_once("{#") {
            return Some(id.trim_end().trim_end_matches('}').to_owned());
        }
        let link = regex::Regex::new(r"\[([^\]]*)\]\([^)]*\)").unwrap();
        let kept: String = link
            .replace_all(text, "$1")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '))
            .collect::<String>()
            .trim()
            .to_lowercase();
        let dashes = regex::Regex::new(r"[-\s]+").unwrap();
        Some(dashes.replace_all(&kept, "-").into())
    }

    #[test]
    fn every_linked_help_page_and_section_is_in_the_guide() {
        let docs = linked_docs();
        assert!(docs.len() >= 8, "{docs:?}");
        for doc in &docs {
            let (file, anchor) = doc.split_once('#').unwrap_or((doc, ""));
            let Ok(text) = std::fs::read_to_string(root().join("docs").join(file)) else {
                panic!("{doc}: docs/{file} isn't there: the website has no such page");
            };
            if !anchor.is_empty() {
                let ids: Vec<String> = text.lines().filter_map(heading_id).collect();
                assert!(
                    ids.iter().any(|id| id == anchor),
                    "{doc}: no section #{anchor} in docs/{file} ({ids:?})"
                );
            }
        }
    }

    /// The same pages on a built website: `python tools/website/build.py` (MDM_SITE_PREVIEW=1
    /// is enough, English), then `MDM_SITE_DIR=target/site cargo test -p mdm-app --
    /// --ignored linked_help_pages_are_on_the_built_site`: each page is a file there, with its
    /// section's id.
    #[test]
    #[ignore = "needs the website built, in MDM_SITE_DIR"]
    fn linked_help_pages_are_on_the_built_site() {
        let out = std::path::PathBuf::from(std::env::var("MDM_SITE_DIR").expect("MDM_SITE_DIR"));
        for doc in linked_docs() {
            let url = site_url(&doc, "en");
            let path = url.strip_prefix(SITE).unwrap();
            let (path, anchor) = path.split_once('#').unwrap_or((path, ""));
            let mut file = out.join(path.trim_start_matches('/'));
            if path.ends_with('/') {
                file.push("index.html");
            }
            let Ok(html) = std::fs::read_to_string(&file) else {
                panic!("{doc}: {url} isn't built ({})", file.display());
            };
            if !anchor.is_empty() {
                let id = format!("id=\"{anchor}\"");
                assert!(html.contains(&id), "{doc}: {url} has no #{anchor}");
            }
            println!("{doc} -> {url}: ok");
        }
    }
}
