//! DDM's own folder can't be written in (made read-only, another person's, its drive gone): DDM
//! can't start, since its list and its one-copy lock live there. Said in the system's own message
//! box, as no window of DDM's is there yet; it used to end with no word.

use std::path::Path;

/// Says that `folder` can't be used and why (`error`, in the system's words).
pub fn say(folder: &Path, error: &std::io::Error) {
    let (folder, error) = (folder.display().to_string(), error.to_string());
    let text = crate::i18n::fmt(
        // i18n: message box when DDM starts and can't write in the folder that holds its list and settings; {folder} its path, {error} the system's words why
        crate::i18n::t(
            "DDM can't start: it can't write in its own folder, {folder}. {error}\n\nCheck that the folder isn't read-only and that its drive is there, then start DDM again.",
        ),
        &[("folder", &folder), ("error", &error)],
    );
    eprintln!("{text}");
    // A test's copy shows nothing on the screen.
    if crate::offscreen() {
        return;
    }
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(crate::i18n::t("Dannex Download Manager"))
        .set_description(text)
        .show();
}
