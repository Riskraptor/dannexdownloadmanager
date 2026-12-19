//! The browser extension's identity and whether a browser has it, shared by the native messaging
//! host (which serves it and notes each browser that starts it) and the app (which offers to
//! install it until one has).

mod seen;
pub use seen::*;

/// The extension's ID loaded unpacked (the public key in extension/manifest.json).
pub const UNPACKED_ID: &str = "nphkobgebehllokfnmfdchmcbolllkif";
/// Its ID in the Chrome Web Store, which signs it with the store's own key
/// (tools/extension/pack.ps1 leaves the manifest's key out of the store's copy). [`store_id`] is
/// `None` while this is not a valid ID (a placeholder), and then nothing names it. Submitted to
/// the store on 2026-11-22 and listed once its review passed ([`STORE_LISTED`]): the native host
/// serves it, and the app, the website and the browsers offer it.
pub const STORE_ID: &str = "plmckdlgphkcfkifahbkonbibfedckih";
/// Whether the store shows the listing (its review passed): the app and the website then link to
/// it, and the browsers are offered it ([`store_page`], [`listed_store_id`]). Until then the app
/// offers the bundled (unpacked) extension and its tutorial.
pub const STORE_LISTED: bool = true;
/// Its IDs in Microsoft Edge Add-ons and Opera add-ons, which give their own; placeholders until
/// listed there, never served then (`valid_id`).
pub const OTHER_STORE_IDS: [&str; 2] = ["EDGE_ADDONS_ID_PENDING", "OPERA_ADDONS_ID_PENDING"];
/// The Firefox add-on's page on addons.mozilla.org: listed since 2.1.0's review (Firefox installs
/// and updates it from there). Empty would mean not listed, and [`firefox_page`] `None`.
pub const FIREFOX_PAGE: &str = "https://addons.mozilla.org/firefox/addon/dannex-download-manager/";

/// The Firefox add-on's page, once listed.
pub fn firefox_page() -> Option<&'static str> {
    (!FIREFOX_PAGE.is_empty()).then_some(FIREFOX_PAGE)
}
/// The Firefox add-on's ID (extension/manifest.firefox.json).
pub const FIREFOX_ID: &str = "integration@dannexdownloadmanager.com";
/// Chrome's update service: an external-install entry naming it makes Chrome offer the store's
/// extension at its next start (developer.chrome.com, "Alternative extension distribution
/// options").
pub const STORE_UPDATE_URL: &str = "https://clients2.google.com/service/update2/crx";
/// Helium's name for the Chrome Web Store's update service (its proxy-extension-downloads.patch,
/// `kChromeWebstoreUpdateURL`): an entry naming it goes through Helium's own services, while
/// Google's address, asked directly without the browser's version, answers "no update" (#685).
pub const HELIUM_STORE_UPDATE_URL: &str = "https://update-url-to-be-replaced.qjz9zk";

/// A Chromium extension ID: 32 letters from a to p.
pub fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// The store's ID, once it is a real one (served by the native host from then on).
pub fn store_id() -> Option<&'static str> {
    valid_id(STORE_ID).then_some(STORE_ID)
}

/// The store's ID once its listing is public ([`STORE_LISTED`]): what may be linked and offered.
pub fn listed_store_id() -> Option<&'static str> {
    store_id().filter(|_| STORE_LISTED)
}

/// The Chromium extensions the native host serves: unpacked, and each store's once it has an ID
/// (before its listing is public, so an install from the store reaches DDM at once).
pub fn chromium_ids() -> Vec<&'static str> {
    std::iter::once(UNPACKED_ID)
        .chain(store_id())
        .chain(OTHER_STORE_IDS.into_iter().filter(|id| valid_id(id)))
        .collect()
}

/// The extension's page in the Chrome Web Store (Chrome, Edge, Brave, Opera and Vivaldi all
/// install from it), once it is listed: the listing's own address, its name then its ID.
pub fn store_page() -> Option<String> {
    listed_store_id()
        .map(|id| format!("https://chromewebstore.google.com/detail/dannex-download-manager/{id}"))
}

/// The Firefox add-on's file, the newest version, as addons.mozilla.org serves it: opened in
/// Firefox, it asks whether to install it, over an older copy too. Once listed.
pub fn firefox_file() -> Option<String> {
    firefox_page().map(|_| {
        "https://addons.mozilla.org/firefox/downloads/latest/dannex-download-manager/latest.xpi"
            .to_owned()
    })
}

/// Whether version `a` is newer than `b`, by their numbers ("2.10.0" is after "2.9.1"; what
/// isn't a number counts as 0, and nothing is newer than itself).
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        let numbers = v.split(['-', '+']).next().unwrap_or_default();
        let mut n: Vec<u64> = numbers.split('.').map(|p| p.parse().unwrap_or(0)).collect();
        while n.last() == Some(&0) {
            n.pop();
        }
        n
    };
    parts(a) > parts(b)
}

/// The tutorial that adds the extension: from the stores, and by hand (a build of its own, or
/// a browser that can't use its store). Its file in docs/: the app opens it on the website, in
/// the interface language (the app's help::page_url).
pub const GUIDE_DOC: &str = "guide-catch-browser-downloads.md";

/// The help page for a browser that doesn't reach Dannex Download Manager, at the section for
/// `why` (the native host's reasons, and the app's own checks): its file in docs/ and the
/// section, as GUIDE_DOC.
pub fn help_doc(why: &str) -> String {
    format!("browser-help.md#{why}")
}

/// Which copy of the extension a browser started the host for, by the caller it names (a
/// Chromium extension's ID, Firefox's add-on ID): `store` (the Chrome Web Store's), `unpacked`
/// (the bundled one, loaded from DDM's folder), `edge-store` and `opera-store` once those stores
/// give theirs, `firefox`; "" for none of ours. Safari's has no caller to name (the host's
/// `--safari`): `safari`.
pub fn copy_of(id: &str) -> &'static str {
    if id == UNPACKED_ID {
        "unpacked"
    } else if store_id() == Some(id) {
        "store"
    } else if id == FIREFOX_ID {
        "firefox"
    } else if valid_id(id) && id == OTHER_STORE_IDS[0] {
        "edge-store"
    } else if valid_id(id) && id == OTHER_STORE_IDS[1] {
        "opera-store"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_chromium_ids() {
        assert!(valid_id(UNPACKED_ID));
        assert!(!valid_id("STORE_ID_PENDING") && !valid_id("abc"));
        // A placeholder store ID is never served, registered or linked; a real one is served
        // at once, and linked and offered only once its listing is public.
        assert_eq!(store_id().is_some(), valid_id(STORE_ID));
        assert!(chromium_ids().iter().all(|id| valid_id(id)));
        assert_eq!(
            listed_store_id().is_some(),
            valid_id(STORE_ID) && STORE_LISTED
        );
        assert_eq!(store_page().is_some(), listed_store_id().is_some());
    }

    /// The unpacked copy (the one the app installs) always reaches the host; a store's copy once
    /// it has its ID, before the listing is public (the manifests' allowed_origins and the host's
    /// own caller check are this list).
    #[test]
    fn unpacked_served_store_once_listed() {
        assert_eq!(UNPACKED_ID, "nphkobgebehllokfnmfdchmcbolllkif");
        let ids = chromium_ids();
        assert!(ids.contains(&UNPACKED_ID), "{ids:?}");
        assert_eq!(ids.contains(&STORE_ID), valid_id(STORE_ID));
        assert_eq!(firefox_page().is_some(), !FIREFOX_PAGE.is_empty());
    }

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert!(newer("2.10.0", "2.9.9") && newer("2.4.5", "2.4") && newer("2.4.5", ""));
        assert!(!newer("2.4.0", "2.4") && !newer("2.4.5", "2.4.5") && !newer("", "0.1"));
        assert!(!newer("0.7.0-rc.1", "0.7.0"));
    }

    /// Each caller the host serves is one copy, by its ID.
    #[test]
    fn copies_by_their_caller() {
        assert_eq!(copy_of(UNPACKED_ID), "unpacked");
        assert_eq!(copy_of(FIREFOX_ID), "firefox");
        assert_eq!(
            copy_of(STORE_ID),
            if valid_id(STORE_ID) { "store" } else { "" }
        );
        assert_eq!(copy_of("EDGE_ADDONS_ID_PENDING"), "");
        assert_eq!(copy_of("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"), "");
    }
}
