//! The browser's shield: block lists in the common filter syntax (EasyList's), compiled once into
//! an engine (Brave's `adblock` crate, MPL-2.0) that answers for each request a page makes, and
//! tells which parts of a page to hide. The app fetches the lists and keeps them and the compiled
//! engine in its own files; nothing here touches the network.

use std::fs;
use std::path::Path;

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;

/// A list larger than this is not a block list.
const MAX_LIST: u64 = 32 * 1024 * 1024;
/// What a page may ask about at once.
const MAX_NAMES: usize = 5_000;

/// Compiles the lists at `paths` into an engine and keeps it at `out` (written beside it, then
/// put in its place). How many rules went in.
pub fn compile(paths: &[&str], out: &str) -> anyhow::Result<usize> {
    let mut set = FilterSet::new(false);
    let mut rules = 0;
    for path in paths {
        let size = fs::metadata(path)?.len();
        anyhow::ensure!(size <= MAX_LIST, "a list of {size} bytes");
        let text = String::from_utf8_lossy(&fs::read(path)?).into_owned();
        rules += text.lines().filter(|l| is_rule(l)).count();
        set.add_filter_list(text, ParseOptions::default());
    }
    anyhow::ensure!(rules > 0, "no rules in the lists");
    let bytes = Engine::new_with_filter_set(set).serialize();
    let part = format!("{out}.part");
    fs::write(&part, bytes)?;
    fs::rename(&part, out)?;
    Ok(rules)
}

fn is_rule(line: &str) -> bool {
    let l = line.trim();
    !l.is_empty() && !l.starts_with('!') && !l.starts_with('[')
}

/// The engine kept at `path`; an error when it is missing or made by another version (the app
/// compiles it again from the lists then).
pub fn load(path: &str) -> anyhow::Result<Engine> {
    let bytes = fs::read(Path::new(path))?;
    let mut engine = Engine::default();
    engine.deserialize(&bytes).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    Ok(engine)
}

/// Whether the request for `url`, made by the page `source` for a `kind` ("script", "image"…),
/// is an ad's or a tracker's.
pub fn blocks(engine: &Engine, url: &str, source: &str, kind: &str) -> bool {
    Request::new(url, source, kind, "get").is_ok_and(|r| engine.check_network_request(&r).should_block())
}

/// What to hide in the page `url` whatever it holds: one selector a line.
pub fn hides(engine: &Engine, url: &str) -> String {
    let mut all: Vec<String> = engine.url_cosmetic_resources(url).hide_selectors.into_iter().collect();
    all.sort_unstable();
    all.join("\n")
}

/// What to hide in the page `url` because of the classes and ids seen in it (each one a line).
pub fn hides_named(engine: &Engine, url: &str, classes: &str, ids: &str) -> String {
    let page = engine.url_cosmetic_resources(url);
    if page.generichide {
        return String::new();
    }
    let names = |s: &str| -> Vec<String> { s.lines().filter(|l| !l.is_empty()).take(MAX_NAMES).map(str::to_owned).collect() };
    let mut all = engine.hidden_class_id_selectors(names(classes), names(ids), &page.exceptions);
    all.sort_unstable();
    all.dedup();
    all.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "[Adblock Plus 2.0]\n! a list\n||ads.example^\n||tracker.example^$third-party\n@@||ads.example/fine.js\n/banner/*$image\n##.ad-box\n##a[href^=\"https://ads.example/\"]\nnews.example##.sponsor\nplain.example#@#.ad-box\n";

    fn engine() -> Engine {
        let dir = std::env::temp_dir().join(format!("ddm-shield-{}-{:?}", std::process::id(), std::thread::current().id()));
        fs::create_dir_all(&dir).unwrap();
        let list = dir.join("list.txt");
        let out = dir.join("engine.dat");
        fs::write(&list, LIST).unwrap();
        let rules = compile(&[list.to_str().unwrap()], out.to_str().unwrap()).unwrap();
        assert_eq!(rules, 8);
        let e = load(out.to_str().unwrap()).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        e
    }

    #[test]
    fn ads_and_trackers_are_stopped_and_the_rest_passes() {
        let e = engine();
        let page = "https://news.example/story";
        assert!(blocks(&e, "https://ads.example/ad.js", page, "script"));
        assert!(blocks(&e, "https://cdn.tracker.example/p.gif", page, "image"));
        assert!(blocks(&e, "https://news.example/banner/1.png", page, "image"));
        assert!(!blocks(&e, "https://news.example/banner/1.png", page, "script"), "the rule is for pictures");
        assert!(!blocks(&e, "https://ads.example/fine.js", page, "script"), "an exception");
        assert!(!blocks(&e, "https://tracker.example/own.js", "https://tracker.example/", "script"), "its own page");
        assert!(!blocks(&e, "https://news.example/app.js", page, "script"));
        assert!(!blocks(&e, "not an address", page, "script"));
    }

    #[test]
    fn what_is_hidden_follows_the_page_and_its_names() {
        let e = engine();
        assert_eq!(hides(&e, "https://news.example/").lines().filter(|l| *l == ".sponsor").count(), 1);
        assert!(!hides(&e, "https://other.example/").contains(".sponsor"));
        assert_eq!(hides_named(&e, "https://other.example/", "top\nad-box", ""), ".ad-box");
        assert_eq!(hides_named(&e, "https://plain.example/", "ad-box", ""), "", "an exception for this site");
        assert_eq!(hides_named(&e, "https://other.example/", "", ""), "");
    }

    #[test]
    fn what_is_no_engine_and_no_list_is_refused() {
        let dir = std::env::temp_dir().join(format!("ddm-shield-bad-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad");
        fs::write(&bad, b"not an engine").unwrap();
        assert!(load(bad.to_str().unwrap()).is_err());
        assert!(load(dir.join("missing").to_str().unwrap()).is_err());
        let empty = dir.join("empty");
        fs::write(&empty, "! only a note\n").unwrap();
        assert!(compile(&[empty.to_str().unwrap()], dir.join("out").to_str().unwrap()).is_err());
        assert!(!dir.join("out").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
