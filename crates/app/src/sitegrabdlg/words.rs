//! What the wizard says: the file type groups' names, the templates' names and what each
//! collects, how a grab ended and why its start page gave nothing.

use super::*;

/// A file type group's name (as the Explore page's check boxes call it).
pub(super) fn group_name(g: Group) -> &'static str {
    match g {
        Group::Images => "Images",
        Group::Video => "Video",
        Group::Audio => "Audio",
        Group::Documents => "Documents",
        Group::Archives => "Archives",
        Group::Programs => "Programs",
        Group::Pages => "Web pages",
        Group::Assets => "Styles, scripts, fonts",
    }
}

pub(super) fn bad_address() -> &'static str {
    // i18n: Site grabber: the start address isn't a web address
    crate::i18n::mark("Type the address of the page to start from (https://…).")
}

pub(super) fn no_types() -> &'static str {
    // i18n: Site grabber: no file type ticked and none typed
    crate::i18n::mark("Choose at least one type of file to collect.")
}

/// A template's name in the drop-down.
pub(super) fn template_name(t: Template) -> &'static str {
    match t {
        // i18n: Site grabber template: every picture of the site
        Template::Images => crate::i18n::t("All images"),
        // i18n: Site grabber template: every sound file of the site
        Template::Audio => crate::i18n::t("All audio"),
        // i18n: Site grabber template: every video file of the site
        Template::Video => crate::i18n::t("All video"),
        // i18n: Site grabber template: every document of the site (PDF, Word…)
        Template::Documents => crate::i18n::t("All documents"),
        // i18n: Site grabber template: the pages and what they need, to read the site without a connection
        Template::Offline => crate::i18n::t("Whole site for offline reading"),
        // i18n: Site grabber template: the user's own settings
        Template::Custom => crate::i18n::t("Custom"),
    }
}

/// What a template collects, under the drop-down.
pub(super) fn template_about(t: Template) -> &'static str {
    match t {
        // i18n: Site grabber: what the All images template collects
        Template::Images => crate::i18n::t(
            "Pictures (JPG, PNG, GIF, WebP and more) on the pages up to two links from the start page.",
        ),
        // i18n: Site grabber: what the All audio template collects
        Template::Audio => crate::i18n::t(
            "Sound files (MP3, M4A, FLAC and more) on the pages up to two links from the start page.",
        ),
        // i18n: Site grabber: what the All video template collects
        Template::Video => crate::i18n::t(
            "Video files (MP4, MKV, WebM and more) on the pages up to two links from the start page.",
        ),
        // i18n: Site grabber: what the All documents template collects
        Template::Documents => crate::i18n::t(
            "Documents (PDF, Word, Excel, text and more) on the pages up to two links from the start page.",
        ),
        // i18n: Site grabber: what the Whole site template collects
        Template::Offline => crate::i18n::t(
            "The pages, three links deep, with their pictures, styles, scripts and media, saved in the site's folders with their links changed to open the saved copies: the site reads offline.",
        ),
        // i18n: Site grabber: what the Custom template collects
        Template::Custom => {
            crate::i18n::t("The file types and settings you choose on the next pages.")
        }
    }
}

/// How a grab ended, in a line.
pub(super) fn end_text(end: &End) -> String {
    match end {
        // i18n: Site grabber: it explored every page within reach
        End::Finished => crate::i18n::t("Done: every page within reach was explored."),
        // i18n: Site grabber: it stopped at the most pages it may explore
        End::MaxPages => crate::i18n::t("Stopped at the most pages to explore."),
        // i18n: Site grabber: it stopped at the most files it may collect
        End::MaxFiles => crate::i18n::t("Stopped at the most files to collect."),
        // i18n: Site grabber: Stop was clicked
        End::Stopped => crate::i18n::t("Stopped. What was found so far is kept."),
        // i18n: Site grabber: the start page gave nothing
        End::Failed(_) => crate::i18n::t("The start page could not be read."),
    }
    .to_owned()
}

/// Why the start page gave nothing.
pub(super) fn fault_text(fault: &Fault) -> String {
    match fault {
        Fault::Status(code) => crate::i18n::fmt(
            // i18n: Site grabber: the server answered the start page with an error; {status} is its number (404)
            crate::i18n::t("The server answered with error {status}. Check the start address."),
            &[("status", &code.to_string())],
        ),
        Fault::Network(e) => {
            tracing::info!("site grabber: the start page failed: {e}");
            // i18n: Site grabber: the start page's server didn't answer
            crate::i18n::t(
                "The server didn't answer. Check the address and your connection (and the proxy in Options).",
            )
            .to_owned()
        }
        // i18n: Site grabber: the start page is one robots.txt keeps robots from
        Fault::Robots => crate::i18n::t(
            "The site's robots.txt asks robots not to visit the start page. Untick Follow the site's robots.txt to grab it anyway.",
        )
        .to_owned(),
        // i18n: Site grabber: the start address leads to a file, not a page
        Fault::NotPage => crate::i18n::t(
            "The start address is a file, not a page, and not of a type being collected.",
        )
        .to_owned(),
    }
}
