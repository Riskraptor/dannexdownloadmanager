//! The download categories: IDM's default ones, Torrents and the user's own, their file types and
//! folders.

use super::*;

/// IDM's default file categories (notes/research/idm-ui-and-integration.md, notes/UI.md), our
/// Torrents (D-021) and the user's own (D-021: Options → Save to → New, the Categories
/// right-click menu). Built-in ones are saved by name, so lists from before load unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    General,
    Compressed,
    Documents,
    Music,
    Programs,
    Video,
    /// Every torrent download (not by file type): its own folder, `Downloads\Torrents`.
    Torrents,
    /// The user's category with this id (`Settings::custom_categories`).
    Custom(u32),
}

/// A category the user made: its name, file types (`MP4 R0*`…, as Options lists them), the sites
/// it is kept to (`example.com`…; none: any) and folder (None: `Downloads\<name>`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomCategory {
    pub id: u32,
    pub name: String,
    pub types: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sites: String,
    pub folder: Option<String>,
}

/// The user's categories as the settings hold them, for code that only has a `Category` (its
/// label, its file types). Set at start and whenever they change (`set_custom`).
static CUSTOM: std::sync::RwLock<Vec<CustomCategory>> = std::sync::RwLock::new(Vec::new());

pub fn set_custom(list: &[CustomCategory]) {
    *CUSTOM.write().unwrap() = list.to_vec();
    types_changed();
}

/// [`Category::of`]'s answers by file type, kept until the categories change: the Link
/// grabber asked it for each of thousands of links, and each answer parsed every category's
/// file types again (40 ms for 5,000 links, 2.3's item 21).
struct ByType {
    /// The categories' version these answers are of ([`TYPES_VERSION`]).
    version: u64,
    answers: std::collections::HashMap<String, Category>,
}

static BY_TYPE: std::sync::LazyLock<std::sync::Mutex<ByType>> = std::sync::LazyLock::new(|| {
    std::sync::Mutex::new(ByType {
        version: 0,
        answers: std::collections::HashMap::new(),
    })
});

/// Counted up each time the categories or their file types change.
static TYPES_VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn types_changed() {
    let sited = Category::named()
        .into_iter()
        .map(|c| Sited {
            category: c,
            sites: words(&c.sites()),
            types: c.extensions(),
        })
        .filter(|s| !s.sites.is_empty())
        .collect();
    *SITED.write().unwrap_or_else(|e| e.into_inner()) = sited;
    TYPES_VERSION.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
}

/// A category kept to certain sites, as looked through for each download.
struct Sited {
    category: Category,
    sites: Vec<String>,
    types: Vec<String>,
}

/// The categories kept to certain sites: made again whenever the categories change.
static SITED: std::sync::RwLock<Vec<Sited>> = std::sync::RwLock::new(Vec::new());

/// Options → Save to → one folder for every download ([`category_folder`]).
static ONE_FOLDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_one_folder(on: bool) {
    ONE_FOLDER.store(on, std::sync::atomic::Ordering::Release);
}

/// `typed` (`a.com, *.b.org`) as a list.
fn words(typed: &str) -> Vec<String> {
    typed
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The kept answer for `ext` at categories' `version`.
fn kept_type(version: u64, ext: &str) -> Option<Category> {
    let by = BY_TYPE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if by.version != version {
        return None;
    }
    by.answers.get(ext).copied()
}

/// `cat` kept for `ext`, found at categories' `version` (one found before a change isn't).
fn keep_type(version: u64, ext: String, cat: Category) {
    let mut by = BY_TYPE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if version != TYPES_VERSION.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    // Names can end in anything: a few thousand kept at most.
    if by.version != version || by.answers.len() >= 4096 {
        by.version = version;
        by.answers.clear();
    }
    by.answers.insert(ext, cat);
}

pub fn custom(id: u32) -> Option<CustomCategory> {
    CUSTOM.read().unwrap().iter().find(|c| c.id == id).cloned()
}

/// A built-in category the user changed (#93): another name, other file types, or deleted.
/// What it doesn't say stays as shipped (its folder lives in `Settings::category_dirs`, under
/// the built-in's `key`, as before).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltinEdit {
    pub category: Category,
    /// The user's name for it, kept as typed (None: the shipped name, translated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its file types, as Options lists them (`MP3 FLAC`; None: the shipped ones).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types: Option<String>,
    /// The sites it is kept to (none: any).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sites: String,
    /// Deleted: not in the Categories pane, Options or Download File Info, and no file goes to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
}

/// The built-in categories' edits as the settings hold them; set at start and whenever they
/// change (`set_builtin`), like `CUSTOM`.
static BUILTIN: std::sync::RwLock<Vec<BuiltinEdit>> = std::sync::RwLock::new(Vec::new());

pub fn set_builtin(list: &[BuiltinEdit]) {
    *BUILTIN.write().unwrap() = list.to_vec();
    types_changed();
}

fn builtin(cat: Category) -> Option<BuiltinEdit> {
    BUILTIN
        .read()
        .unwrap()
        .iter()
        .find(|e| e.category == cat)
        .cloned()
}

/// `types` (`MP3 *.flac, R0*`) as a list of lower-case patterns.
fn parse_types(types: &str) -> Vec<String> {
    types
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .map(|t| t.trim_start_matches("*.").trim_start_matches('.'))
        .filter(|t| !t.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Does `ext` (lower case) match a file-type pattern (`mp4`, `r0*`)?
fn type_matches(pattern: &str, ext: &str) -> bool {
    let pattern = pattern.to_ascii_lowercase();
    match pattern.strip_suffix('*') {
        Some(prefix) => ext.starts_with(prefix),
        None => ext == pattern,
    }
}

impl Category {
    /// IDM's named categories, then Torrents.
    pub const BUILT_IN: [Category; 6] = [
        Category::Compressed,
        Category::Documents,
        Category::Music,
        Category::Programs,
        Category::Video,
        Category::Torrents,
    ];

    /// The named categories: the built-in ones not deleted, then the user's (as in the
    /// Categories tree).
    pub fn named() -> Vec<Category> {
        let custom = CUSTOM.read().unwrap();
        Category::BUILT_IN
            .into_iter()
            .filter(|c| !c.deleted())
            .chain(custom.iter().map(|c| Category::Custom(c.id)))
            .collect()
    }

    /// A built-in category the user deleted (#93).
    pub fn deleted(self) -> bool {
        !self.is_custom() && builtin(self).is_some_and(|e| e.deleted)
    }

    /// Can its name and file types be changed, and can it be deleted? The user's categories and
    /// the built-in ones by file type; not General (where everything else goes) nor Torrents
    /// (by source, not by file type).
    pub fn editable(self) -> bool {
        !matches!(self, Category::General | Category::Torrents)
    }

    /// The name settings and folders know it by, whatever the user renamed it to: a built-in
    /// one's English name (`Downloads\Music`, Options' stored folder), the user's for theirs.
    pub fn key(self) -> std::borrow::Cow<'static, str> {
        match self {
            Category::Custom(_) => self.label(),
            c => std::borrow::Cow::Borrowed(c.shipped_name()),
        }
    }

    /// A built-in category's name as shipped (English; shown translated).
    fn shipped_name(self) -> &'static str {
        match self {
            // i18n: category name: files of no particular kind
            Category::General => crate::i18n::mark("General"),
            // i18n: category name: compressed archives (zip, rar, 7z)
            Category::Compressed => crate::i18n::mark("Compressed"),
            // i18n: category name: documents (pdf, doc…)
            Category::Documents => crate::i18n::mark("Documents"),
            // i18n: category name: audio files
            Category::Music => crate::i18n::mark("Music"),
            // i18n: category name: programs and installers (exe, msi)
            Category::Programs => crate::i18n::mark("Programs"),
            // i18n: category name: video files
            Category::Video => crate::i18n::mark("Video"),
            // i18n: category name: torrent downloads (BitTorrent)
            Category::Torrents => crate::i18n::mark("Torrents"),
            Category::Custom(_) => "",
        }
    }

    /// The category whose folder its downloads go to: itself, or General with one folder for
    /// every download.
    pub fn saved_as(self) -> Category {
        match ONE_FOLDER.load(std::sync::atomic::Ordering::Acquire) {
            true => Category::General,
            false => self,
        }
    }

    /// The name as shown, in the interface language (the user's names as typed).
    pub fn shown(self) -> String {
        match self {
            Category::Custom(_) => self.label().into_owned(),
            c => match builtin(c).and_then(|e| e.name) {
                Some(name) => name,
                None => c.shipped_shown(),
            },
        }
    }

    /// A built-in category's shipped name in the interface language.
    pub fn shipped_shown(self) -> String {
        crate::i18n::t(self.shipped_name()).to_owned()
    }

    /// Every category: General first.
    pub fn all() -> Vec<Category> {
        std::iter::once(Category::General)
            .chain(Category::named())
            .collect()
    }

    /// The name: English for built-in ones as shipped (shown translated, `t`), the user's for
    /// theirs and for a built-in one they renamed. Settings and folders use [`Self::key`].
    pub fn label(self) -> std::borrow::Cow<'static, str> {
        use std::borrow::Cow::{Borrowed, Owned};
        match self {
            Category::Custom(id) => Owned(custom(id).map_or_else(|| "?".to_owned(), |c| c.name)),
            c => match builtin(c).and_then(|e| e.name) {
                Some(name) => Owned(name),
                None => Borrowed(c.shipped_name()),
            },
        }
    }

    /// The user's own category (editable, deletable)?
    pub fn is_custom(self) -> bool {
        matches!(self, Category::Custom(_))
    }

    fn extensions(self) -> Vec<String> {
        if let Some(types) = builtin(self).and_then(|e| e.types) {
            return parse_types(&types);
        }
        self.shipped_extensions()
    }

    /// The sites it is kept to, as typed (empty: any).
    pub fn sites(self) -> String {
        match self {
            Category::Custom(id) => custom(id).map(|c| c.sites).unwrap_or_default(),
            c => builtin(c).map(|e| e.sites).unwrap_or_default(),
        }
    }

    /// A built-in category's file types as shipped (the user's: theirs).
    fn shipped_extensions(self) -> Vec<String> {
        let fixed: &[&str] = match self {
            Category::General | Category::Torrents => &[],
            // Archives, and the images of discs and disks.
            Category::Compressed => &[
                "zip", "rar", "r0*", "r1*", "arj", "gz", "sit", "sitx", "sea", "ace", "bz2", "7z",
                "zipx", "tar", "tgz", "gzip", "tbz", "tbz2", "bz", "xz", "txz", "lzma", "lz",
                "lz4", "lzh", "zst", "tzst", "z", "cab", "00*", "iso", "img", "nrg", "mdf", "mds",
                "vhd", "vhdx", "vmdk", "vdi", "qcow2", "wim",
            ],
            Category::Documents => &[
                "doc", "pdf", "ppt", "pps", "docx", "pptx", "ppsx", "xls", "xlsx", "xlsm", "odt",
                "ods", "odp", "rtf", "epub", "mobi", "azw", "azw3", "fb2", "djvu", "cbz", "cbr",
            ],
            Category::Music => &[
                "mp3", "wav", "wma", "mpa", "ram", "ra", "aac", "aif", "m4a", "tsa", "flac",
                "opus", "aiff", "ape", "wv", "mka", "m4b", "mid", "midi", "dsf", "dff",
            ],
            Category::Programs => &[
                "exe",
                "msi",
                "msix",
                "msixbundle",
                "appx",
                "appxbundle",
                "msp",
                "msu",
                "apk",
                "apks",
                "apkm",
                "xapk",
                "aab",
                "ipa",
                "dmg",
                "pkg",
                "deb",
                "rpm",
                "appimage",
                "flatpak",
                "snap",
                "run",
                "jar",
            ],
            Category::Video => &[
                "avi", "mpg", "mpe", "mpeg", "asf", "wmv", "mov", "qt", "rm", "mp4", "flv", "m4v",
                "webm", "ogv", "ogg", "mkv", "ts", "tsv", "3gp", "m2ts", "mts", "vob", "rmvb",
                "divx", "f4v", "ogm",
            ],
            Category::Custom(id) => {
                return custom(id)
                    .map(|c| parse_types(&c.types))
                    .unwrap_or_default();
            }
        };
        fixed.iter().map(|e| (*e).to_owned()).collect()
    }

    /// A built-in category's file types as shipped, as Options writes them (`ZIP RAR R0*`).
    pub fn shipped_types_text(self) -> String {
        upper_list(&self.shipped_extensions())
    }

    /// Options → Save to: "Automatically put in this category the following file types".
    pub fn types_text(self) -> String {
        match self {
            Category::General => {
                crate::i18n::t("The file types that are not listed in any other category").into()
            }
            Category::Torrents => {
                crate::i18n::t("Torrent downloads (magnet links and .torrent files)").into()
            }
            c => upper_list(&c.extensions()),
        }
    }

    /// The category a download falls into: a category kept to certain sites takes what comes from
    /// them (of its file types; everything when it names none) before the others ([`Self::of`]).
    /// `from`: the page it was found on, then its own address.
    pub fn of_download(file_name: &str, from: &[Option<&str>]) -> Category {
        Category::of_site(file_name, from).unwrap_or_else(|| Category::of(file_name))
    }

    /// The category kept to the site a download comes from, if one takes it.
    pub fn of_site(file_name: &str, from: &[Option<&str>]) -> Option<Category> {
        let sited = SITED.read().unwrap_or_else(|e| e.into_inner());
        if sited.is_empty() {
            return None;
        }
        let ext = file_name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .unwrap_or_default();
        let takes =
            |s: &&Sited| s.types.is_empty() || s.types.iter().any(|p| type_matches(p, &ext));
        from.iter().flatten().find_map(|address| {
            let host = mdm_ipc::capture::host_of(address);
            sited
                .iter()
                .filter(|s| {
                    s.sites
                        .iter()
                        .any(|site| mdm_ipc::capture::site_listed(&host, site))
                })
                .find(takes)
                .map(|s| s.category)
        })
    }

    /// The category a file name falls into: the user's categories first (that is why they made
    /// one), then IDM's; Torrents only by source, never by name.
    pub fn of(file_name: &str) -> Category {
        let Some((_, ext)) = file_name.rsplit_once('.') else {
            return Category::General;
        };
        let ext = ext.to_ascii_lowercase();
        let version = TYPES_VERSION.load(std::sync::atomic::Ordering::Acquire);
        if let Some(cat) = kept_type(version, &ext) {
            return cat;
        }
        let cat = Category::by_type(&ext);
        keep_type(version, ext, cat);
        cat
    }

    /// The category whose file types take `ext` (lower case), the user's first.
    fn by_type(ext: &str) -> Category {
        let custom: Vec<Category> = CUSTOM
            .read()
            .unwrap()
            .iter()
            .map(|c| Category::Custom(c.id))
            .collect();
        // A deleted built-in takes no file: its types go to another category, or to General.
        custom
            .into_iter()
            .chain(Category::BUILT_IN.into_iter().filter(|c| !c.deleted()))
            // One kept to certain sites takes nothing by its name alone.
            .filter(|c| words(&c.sites()).is_empty())
            .find(|c| c.extensions().iter().any(|p| type_matches(p, ext)))
            .unwrap_or(Category::General)
    }

    /// Default folder: `Downloads\` for General, `Downloads\<Category>\` otherwise (a user's
    /// category: its own folder when it has one).
    pub fn folder(self, downloads: &Path) -> PathBuf {
        match self {
            Category::Custom(id) => match custom(id) {
                Some(CustomCategory {
                    folder: Some(f), ..
                }) => PathBuf::from(f),
                _ => self.default_folder(downloads),
            },
            c => c.default_folder(downloads),
        }
    }

    /// The folder it has when none was chosen: `Downloads\<name>` (General: `Downloads\`).
    pub fn default_folder(self, downloads: &Path) -> PathBuf {
        match self {
            Category::General => downloads.to_owned(),
            Category::Custom(id) => match custom(id) {
                Some(c) => downloads.join(mdm_engine::naming::sanitize(&c.name)),
                None => downloads.to_owned(),
            },
            // The shipped name, whatever it is called now: renaming doesn't move a folder.
            c => downloads.join(c.key().as_ref()),
        }
    }
}

/// `["zip", "r0*"]` as Options writes it: `ZIP R0*`.
fn upper_list(exts: &[String]) -> String {
    exts.iter()
        .map(|e| e.to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The base folder that categories without their own folder live under (#556): General's
/// folder when one was chosen in Options → Save to, else `downloads`.
pub fn default_downloads<'a>(
    downloads: &'a Path,
    dirs: &'a [(String, String)],
) -> std::borrow::Cow<'a, Path> {
    let general = Category::General.key();
    dirs.iter()
        .find(|(c, _)| *c == *general)
        .map(|(_, d)| std::borrow::Cow::Owned(crate::dialogs::resolve_path(d)))
        .unwrap_or(std::borrow::Cow::Borrowed(downloads))
}

/// The folder a category's downloads are saved to: its own ([`own_folder`]), or General's with
/// Options → Save to → one folder for every download.
pub fn category_folder(cat: Category, downloads: &Path, dirs: &[(String, String)]) -> PathBuf {
    own_folder(cat.saved_as(), downloads, dirs)
}

/// The category's own folder: the one chosen in Options → Save to (or remembered from Download
/// File Info), else the default under [`default_downloads`] (#556).
pub fn own_folder(cat: Category, downloads: &Path, dirs: &[(String, String)]) -> PathBuf {
    let base = default_downloads(downloads, dirs);
    if cat.is_custom() {
        return cat.folder(&base);
    }
    let key = cat.key();
    dirs.iter()
        .find(|(c, _)| *c == *key)
        // A folder may be saved as shown, relative to the user's home.
        .map(|(_, d)| crate::dialogs::resolve_path(d))
        .unwrap_or_else(|| cat.folder(&base))
}
