//! Names for files whose own name says nothing (`9f3c2e1b7d4e5f6a.zip`): the words the page shows
//! for their link, when those say what it is.

use mdm_extract::VolumeKind;
use url::Url;

use super::Grabber;
use super::link::{extension, web_page};

/// What links say whatever they lead to, beside the words `mdm_engine::naming::says_nothing`
/// knows: these name no file.
const LINK_WORDS: [&str; 40] = [
    "click",
    "here",
    "get",
    "mirror",
    "link",
    "links",
    "direct",
    "server",
    "now",
    "free",
    "open",
    "view",
    "save",
    "this",
    "it",
    "to",
    "the",
    "your",
    "start",
    "continue",
    "more",
    "fast",
    "slow",
    "premium",
    "high",
    "speed",
    "alternative",
    "external",
    "local",
    "button",
    "install",
    "full",
    "torrent",
    "magnet",
    "kb",
    "mb",
    "gb",
    "kib",
    "mib",
    "gib",
];

/// "Download", as pages in other languages write it on their links.
const DOWNLOAD_WORDS: [&str; 20] = [
    "herunterladen",
    "télécharger",
    "téléchargement",
    "descargar",
    "descarga",
    "scarica",
    "baixar",
    "transferir",
    "downloaden",
    "pobierz",
    "stáhnout",
    "indir",
    "скачать",
    "завантажити",
    "下载",
    "下載",
    "ダウンロード",
    "다운로드",
    "تحميل",
    "تنزيل",
];

/// A name for the file `name` (at `url`, linked from `page`) made of `text`, the page's words for
/// its link. None when its own name says what it is, or the words don't.
pub(super) fn by_words(name: &str, text: &str, page: Option<&str>, url: &Url) -> Option<String> {
    let ext = extension(name);
    if ext.is_empty() || web_page(name) || !mdm_engine::naming::says_nothing(name, &[]) {
        return None;
    }
    // A page in an older encoding, read as what it isn't.
    if text.contains('\u{FFFD}') {
        return None;
    }
    let text = text.trim();
    let text = match text.rsplit_once('.') {
        Some((stem, e)) if e.eq_ignore_ascii_case(&ext) => stem,
        _ => text,
    };
    let here = crate::i18n::t("Download").to_lowercase();
    let says = |word: &str| {
        let w = word.to_lowercase();
        w.chars().filter(|c| c.is_alphabetic()).count() >= 2
            && !LINK_WORDS.contains(&w.as_str())
            && !DOWNLOAD_WORDS.contains(&w.as_str())
            && w != ext
            && w != here
            && !mdm_engine::naming::says_nothing(&w, &[])
    };
    if !text.split(|c: char| !c.is_alphanumeric()).any(says) {
        return None;
    }
    let stem = mdm_engine::naming::title_stem([text], page, &[url.as_str()])?;
    Some(mdm_engine::naming::sanitize(&format!("{stem}.{ext}")))
}

impl Grabber {
    /// Link `i`'s file takes its name from its words on the page, when its own says nothing. Words
    /// several links share ("Download the file") are no file's name, nor is a split archive's
    /// volume renamed: its names belong together.
    pub(super) fn name_by_words(&mut self, i: usize) {
        let l = &self.links[i];
        let shared = |text: &str| self.texts.get(&text.to_lowercase()).is_some_and(|n| *n > 1);
        if l.video()
            || l.found.inside.is_some()
            || l.text().is_empty()
            || shared(l.text())
            || self.one_of_a_set(i)
        {
            return;
        }
        let page = l.found.referer.as_deref();
        if let Some(name) = by_words(&l.name, l.text(), page, &l.url) {
            let l = &mut self.links[i];
            l.name = name;
            l.named = true;
            l.renamed();
        }
    }

    /// Whether link `i` is a split archive's volume. A lone `.rar` reads as an old archive's
    /// first: it is one only with its others here (`.r00`, `.r01`...).
    fn one_of_a_set(&self, i: usize) -> bool {
        let Some(v) = &self.links[i].volume else {
            return false;
        };
        v.kind != VolumeKind::RarOld
            || v.index != 1
            || self.links.iter().any(|l| {
                l.volume.as_ref().is_some_and(|o| {
                    o.index > 1 && o.kind == v.kind && o.base.eq_ignore_ascii_case(&v.base)
                })
            })
    }
}
