//! One link of Link grabber: what it is (its name, kind of file, size), what looking it up found,
//! and the rules that read a file's name and kind from an address or a server's answer.

use std::path::PathBuf;

use url::Url;

use crate::transfer::Imported;

/// What looking a link up found.
#[derive(Clone, Debug, PartialEq)]
pub enum LinkState {
    Unchecked,
    Checking,
    /// A file: its name and size are the server's.
    Online,
    /// A web page, not a file.
    Page,
    /// The server said it isn't there (404, 410).
    Offline(u16),
    /// 401 or 403: a login or the page's cookies are needed.
    NeedsLogin,
    /// The server asked to wait (429, 503).
    Busy,
    /// Anything else, in the interface language.
    Failed(String),
}

impl LinkState {
    /// Its place when the list is sorted by size: files first, then the rest.
    pub(super) fn rank(&self) -> u8 {
        match self {
            LinkState::Online => 0,
            LinkState::Checking => 1,
            LinkState::Unchecked => 2,
            LinkState::Busy => 3,
            LinkState::NeedsLogin => 4,
            LinkState::Page => 5,
            LinkState::Offline(_) => 6,
            LinkState::Failed(_) => 7,
        }
    }
}

/// A look-up's answer: the server's name and size, or why the link is no file.
pub type Answer = Result<mdm_engine::ProbeInfo, LinkState>;

/// The kinds of file the window filters by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Video,
    Audio,
    Archive,
    Document,
    Program,
    Image,
    Other,
    /// A video's page on a video site: no file, it goes to Download video (videos.rs).
    Videos,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Video,
        Kind::Audio,
        Kind::Archive,
        Kind::Document,
        Kind::Program,
        Kind::Image,
        Kind::Other,
        Kind::Videos,
    ];

    /// A file's kind, by its extension (a split archive's volumes are archives).
    pub fn of(name: &str) -> Kind {
        if mdm_extract::volume_key(name).is_some() {
            return Kind::Archive;
        }
        let ext = extension(name);
        let is = |list: &[&str]| list.contains(&ext.as_str());
        if is(&[
            "mp4", "mkv", "avi", "webm", "mov", "m4v", "flv", "wmv", "mpg", "mpeg", "mpe", "ts",
            "m2ts", "mts", "3gp", "ogv", "asf", "rm", "rmvb", "vob", "divx",
        ]) {
            Kind::Video
        } else if is(&[
            "mp3", "m4a", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aif", "aiff", "alac",
            "ape", "mka", "mid", "midi", "ra", "mpa",
        ]) {
            Kind::Audio
        } else if is(&[
            "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz", "xz", "txz", "zst", "lz", "lzma",
            "cab", "arj", "ace", "iso", "img", "001", "sit", "sitx",
        ]) || ext.starts_with('r')
            && ext.len() == 3
            && ext[1..].bytes().all(|b| b.is_ascii_digit())
        {
            Kind::Archive
        } else if is(&[
            "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pps", "ppsx", "odt", "ods", "odp",
            "rtf", "txt", "csv", "epub", "mobi", "azw3", "djvu", "md", "xps", "chm",
        ]) {
            Kind::Document
        } else if is(&[
            "exe",
            "msi",
            "msix",
            "msixbundle",
            "appx",
            "apk",
            "dmg",
            "pkg",
            "deb",
            "rpm",
            "appimage",
            "flatpak",
            "snap",
            "jar",
            "bat",
            "cmd",
            "sh",
            "run",
            "bin",
        ]) {
            Kind::Program
        } else if is(&[
            "jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "svg", "heic", "heif",
            "avif", "ico", "psd", "raw", "cr2", "nef", "jxl",
        ]) {
            Kind::Image
        } else {
            Kind::Other
        }
    }

    /// Its name on the filter's buttons (English, translated where drawn).
    pub fn label(self) -> &'static str {
        match self {
            // i18n: Link grabber: a filter button: links to video files
            Kind::Video => crate::i18n::mark("Video"),
            // i18n: Link grabber: a filter button: links to sound files (music)
            Kind::Audio => crate::i18n::mark("Audio"),
            // i18n: Link grabber: a filter button: links to archives (zip, rar, 7z) and disc images
            Kind::Archive => crate::i18n::mark("Archives"),
            // i18n: Link grabber: a filter button: links to documents (pdf, doc, ebooks)
            Kind::Document => crate::i18n::mark("Documents"),
            // i18n: Link grabber: a filter button: links to programs and installers (exe, msi, apk)
            Kind::Program => crate::i18n::mark("Programs"),
            // i18n: Link grabber: a filter button: links to pictures (jpg, png, gif)
            Kind::Image => crate::i18n::mark("Images"),
            // i18n: Link grabber: a filter button: links to any other kind of file
            Kind::Other => crate::i18n::mark("Other"),
            // i18n: Link grabber: a filter button: links to videos' own pages on video sites (YouTube, Vimeo), not to files
            Kind::Videos => crate::i18n::mark("Videos"),
        }
    }

    pub(super) fn index(self) -> usize {
        self as usize
    }
}

/// A name's extension, lowercase ("" without one).
pub(super) fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty() && e.len() <= 12 && !e.contains(['/', '\\', ' ']))
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// A web page's name rather than a file's (IDM's "Hide HTML files").
pub fn web_page(name: &str) -> bool {
    matches!(
        extension(name).as_str(),
        "htm" | "html" | "shtml" | "xhtml" | "php" | "asp" | "aspx" | "jsp" | "cgi"
    )
}

/// A name that says which file it is: an extension, and not a web page's (`report.pdf`, not
/// `download` nor `view.php`).
pub(super) fn file_like(name: &str) -> bool {
    !extension(name).is_empty() && !web_page(name)
}

/// The name a look-up gives link `old`: the server's own (Content-Disposition, a debrid
/// service's), else the address it ended at when that names a file or the link's own name didn't
/// (a CDN's `9f3c…?token=` never replaces `holiday.zip`).
pub(super) fn better_name(old: &str, info: &mdm_engine::ProbeInfo) -> String {
    let probed = mdm_engine::naming::sanitize(&info.file_name);
    let from_final = mdm_engine::naming::file_name(None, &info.final_url);
    if probed.is_empty() {
        return old.to_owned();
    }
    if probed != from_final || file_like(&probed) || !file_like(old) {
        probed
    } else {
        old.to_owned()
    }
}

/// An address as the window tells links apart: without its `#fragment` (one file whatever part
/// of a page it points at).
pub(super) fn address_key(u: &Url) -> String {
    let mut u = u.clone();
    u.set_fragment(None);
    u.into()
}

/// A host as the Site groups show it: lowercase, without "www.".
pub(super) fn site_of(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    host.strip_prefix("www.").unwrap_or(&host).to_owned()
}

pub struct Link {
    /// The page of one video (videos.rs): what tells it from others
    /// (`mdm_tools::lists::video_key`). None: a file, or a page of another kind.
    pub(super) video: Option<String>,
    pub found: Imported,
    pub(super) url: Url,
    pub name: String,
    /// The name is the server's (looked up): the download keeps it.
    pub(super) named: bool,
    pub size: Option<u64>,
    pub state: LinkState,
    /// A folder being read for its files (pages.rs): not looked up, and gone once they are here.
    pub(super) folder: bool,
    pub on: bool,
    /// Ticked or unticked by hand: what the window would tick by itself no longer applies.
    pub(super) touched: bool,
    /// In the download list already.
    pub(super) known: bool,
    /// Taken out of the window (Delete): neither shown nor added.
    pub(super) removed: bool,
    /// What its name says, made again when the name changes (the list is made again often, of
    /// thousands of links): its kind of file, whether it is a file's name ([`file_like`]) or a
    /// web page's ([`web_page`]), the split archive's volume it is, and where the search looks
    /// (name, text, address), lowercase.
    pub(super) kind: Kind,
    pub(super) file_named: bool,
    pub(super) page_named: bool,
    pub(super) volume: Option<mdm_extract::Volume>,
    pub(super) hay: String,
    /// Its site's index in `Grabber::sites`.
    pub(super) site: usize,
    /// Where its look-up ended (after redirects), without a #fragment: two links ending at the
    /// same address are one file.
    pub(super) landed: Option<String>,
    /// The first link to the same file, when this one is a second link to it (shown once).
    pub(super) dup_of: Option<usize>,
    /// The split archive it is a volume of (`Grabber::sets`), with the others there.
    pub(super) set: Option<usize>,
    /// Whether its file is on the disk already, at the path last asked about (None: not known
    /// yet).
    pub(super) on_disk: Option<bool>,
    pub(super) disk_path: Option<PathBuf>,
}

impl Link {
    pub(super) fn new(found: Imported, url: Url, site: usize, known: bool) -> Link {
        let inside = found.inside.as_ref();
        let video = super::videos::key(&url).filter(|_| inside.is_none());
        let name = match (&video, inside) {
            (Some(key), _) => super::videos::name(&found.text, key),
            (None, Some(file)) => file.name.clone(),
            (None, None) => {
                mdm_engine::naming::sanitize(&mdm_engine::naming::file_name(None, &url))
            }
        };
        let named = inside.is_some_and(|f| f.named);
        let size = inside.and_then(|f| f.size);
        // What its folder's list says is all there is to know.
        let state = match inside {
            Some(f) if !f.ask => LinkState::Online,
            _ => LinkState::Unchecked,
        };
        let mut link = Link {
            video,
            found,
            url,
            name,
            named,
            size,
            state,
            folder: false,
            on: !known,
            touched: false,
            known,
            removed: false,
            kind: Kind::Other,
            file_named: false,
            page_named: false,
            volume: None,
            hay: String::new(),
            site,
            landed: None,
            dup_of: None,
            set: None,
            on_disk: None,
            disk_path: None,
        };
        link.renamed();
        link
    }

    /// The text the page shows for it (the link's words, a picture's description).
    pub fn text(&self) -> &str {
        &self.found.text
    }

    pub fn known(&self) -> bool {
        self.known
    }

    pub fn on_disk(&self) -> bool {
        self.on_disk == Some(true)
    }

    pub fn address(&self) -> &Url {
        &self.url
    }

    /// The split archive it is a volume of.
    pub fn set(&self) -> Option<usize> {
        self.set
    }

    /// A web page rather than a file: its look-up said so, or (not looked up as a file) its
    /// name is a page's or no file's (`about`, `view.php`). A file the server names is a file,
    /// whatever its extension, but for a page's own (`.html`).
    pub fn page(&self) -> bool {
        if self.video() {
            return false;
        }
        match self.state {
            LinkState::Page => true,
            // A folder's list has files, whatever they are called.
            _ if self.found.inside.is_some() => false,
            LinkState::Online => self.page_named,
            _ => !self.file_named,
        }
    }

    /// The page of one video, for Download video.
    pub fn video(&self) -> bool {
        self.video.is_some()
    }

    /// Ticked by the window itself: a file (or not known to be none) not in the list or on the
    /// disk already, and not a second link to a file.
    pub(super) fn wanted(&self) -> bool {
        !self.known
            && self.dup_of.is_none()
            && self.on_disk != Some(true)
            && !self.page()
            && !matches!(self.state, LinkState::Offline(_) | LinkState::Failed(_))
    }

    /// Looked up first: links whose names say they are files.
    pub(super) fn first_to_look_up(&self) -> bool {
        self.file_named
    }

    /// The folders a folder's file is in, as one line; empty for any other link.
    pub(super) fn folders(&self) -> String {
        (self.found.inside.as_ref()).map_or_else(String::new, |f| f.folders.join("/"))
    }

    /// Whether it is looked up at all, now or before.
    pub(super) fn looked_up(&self) -> bool {
        let told = self.found.inside.as_ref().is_some_and(|f| !f.ask);
        !(self.known || self.removed || self.folder || told || self.video())
    }

    /// Waiting for its look-up (a video's page has none here: Download video looks it up).
    pub(super) fn waits(&self) -> bool {
        self.state == LinkState::Unchecked && self.looked_up()
    }

    pub(super) fn renamed(&mut self) {
        // A video's title may end as a file's name would ("Part 2.001").
        let file = !self.video();
        self.kind = if file {
            Kind::of(&self.name)
        } else {
            Kind::Videos
        };
        self.file_named = file && file_like(&self.name);
        self.page_named = file && web_page(&self.name);
        self.volume = mdm_extract::volume_key(&self.name).filter(|_| file);
        self.hay = format!(
            "{}\n{}\n{}",
            self.name.to_lowercase(),
            self.found.text.to_lowercase(),
            self.url.as_str().to_lowercase()
        );
    }

    /// A look-up's answer taken: its name, size and where it ended, or why it is no file.
    /// True when its name changed.
    pub(super) fn answer(&mut self, answer: Answer) -> bool {
        match answer {
            Ok(info) => {
                self.state = LinkState::Online;
                self.size = info.size;
                self.landed = Some(address_key(&info.final_url));
                // A folder's file keeps the name it has there.
                let listed = self.found.inside.as_ref().is_some_and(|f| f.named);
                let name = match listed {
                    true => self.name.clone(),
                    false => better_name(&self.name, &info),
                };
                self.named = true;
                if name != self.name {
                    self.name = name;
                    self.renamed();
                    return true;
                }
                false
            }
            Err(state) => {
                self.state = state;
                false
            }
        }
    }
}

/// What looking a link up found, as its row says it (short: it shares the Size column).
pub fn state_text(s: &LinkState) -> String {
    match s {
        LinkState::Unchecked | LinkState::Online => String::new(),
        LinkState::Checking => crate::i18n::t("Checking...").to_owned(),
        // i18n: Link grabber, in a link's Size column: the link leads to a web page, not a file
        LinkState::Page => crate::i18n::t("Web page").to_owned(),
        LinkState::Offline(code) => crate::i18n::fmt(
            // i18n: Link grabber, a link's status: the server hasn't the file; {status} is the HTTP code (404)
            crate::i18n::t("Offline ({status})"),
            &[("status", &code.to_string())],
        ),
        // i18n: Link grabber, a link's status: the server wants a login (401, 403)
        LinkState::NeedsLogin => crate::i18n::t("Needs a login").to_owned(),
        // i18n: Link grabber, a link's status: the server asked to try later (429, 503)
        LinkState::Busy => crate::i18n::t("Busy, try later").to_owned(),
        LinkState::Failed(why) => why.clone(),
    }
}

/// A look-up's failure as a link's state.
pub fn state_of(e: &mdm_engine::Error) -> LinkState {
    match e {
        mdm_engine::Error::GotWebPage | mdm_engine::Error::GotMessage(_) => LinkState::Page,
        mdm_engine::Error::Status(s) => match s.as_u16() {
            404 | 410 => LinkState::Offline(s.as_u16()),
            401 | 403 => LinkState::NeedsLogin,
            429 | 503 => LinkState::Busy,
            _ => LinkState::Failed(crate::errors::describe(e)),
        },
        mdm_engine::Error::Throttled(..) => LinkState::Busy,
        _ => LinkState::Failed(crate::errors::describe(e)),
    }
}
