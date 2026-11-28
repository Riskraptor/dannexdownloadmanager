//! What File Properties, the list and the warning say about a file's safety, in the interface
//! language.

use super::{Content, Reason, VtStatus, Warning, queued, vt_status, warnings};

/// How a line about a file's safety is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Danger,
    Caution,
    Good,
    Plain,
}

impl Tone {
    pub fn color(self) -> egui::Color32 {
        match self {
            Tone::Danger => crate::winui::ERROR(),
            Tone::Caution => crate::theme::colors().warning,
            Tone::Good => crate::winui::SUCCESS(),
            Tone::Plain => crate::winui::MUTED(),
        }
    }
}

/// A warning in words (the warning before Open, File Properties).
pub fn warning_text(w: &Warning) -> String {
    match w {
        Warning::Flagged { malicious, of } => flagged_text(*malicious, *of),
        Warning::Disguised { real, ext } => disguise_text(*real, ext),
        Warning::Unusual(r) => reason_text(*r).to_owned(),
    }
}

fn flagged_text(malicious: u32, of: u32) -> String {
    crate::i18n::fmt(
        // i18n: VirusTotal's verdict on a downloaded file: {n} of {total} antivirus engines on VirusTotal flag it as malicious
        &crate::i18n::tn(
            malicious as u64,
            "{n} of {total} security vendors flag it on VirusTotal",
            "{n} of {total} security vendors flag it on VirusTotal",
        ),
        &[
            ("n", &crate::i18n::integer(malicious as u64)),
            ("total", &crate::i18n::integer(of as u64)),
        ],
    )
}

/// A file whose content isn't what its name says, in words.
pub fn disguise_text(real: Content, ext: &str) -> String {
    let ext = ext.to_ascii_uppercase();
    let text = match real {
        // i18n: a downloaded file is really a Windows program though its name says otherwise; {ext} its extension in capitals ("MP4", "PDF")
        Content::WindowsProgram => crate::i18n::t("A Windows program disguised as {ext}"),
        // i18n: a downloaded file is really a Linux program though its name says otherwise; {ext} its extension in capitals ("MP4", "PDF")
        Content::LinuxProgram => crate::i18n::t("A Linux program disguised as {ext}"),
        // i18n: a downloaded file is really a Mac program though its name says otherwise; {ext} its extension in capitals ("MP4", "PDF")
        Content::MacProgram => crate::i18n::t("A Mac program disguised as {ext}"),
        // i18n: a downloaded file is really a web page (often the site's error page) though its name says otherwise; {ext} its extension in capitals ("ZIP", "EXE")
        _ => crate::i18n::t("A web page saved as {ext}"),
    };
    crate::i18n::fmt(text, &[("ext", &crate::i18n::ltr(&ext))])
}

fn reason_text(r: Reason) -> &'static str {
    match r {
        // i18n: why a downloaded program gets a warning before it opens: it came over http:// or ftp://, which anyone on the way could change
        Reason::Unencrypted => crate::i18n::t("It came over an unencrypted connection"),
        // i18n: why a downloaded program gets a warning before it opens: its address is a bare IP address on the internet, not a site's name
        Reason::BareAddress => crate::i18n::t("It came from a bare IP address, not a named site"),
        // i18n: why a downloaded program gets a warning before it opens: the site's name is written in letters made to look like others (a look-alike of a known site)
        Reason::LookAlike => crate::i18n::t("Its site's name uses look-alike letters"),
        // i18n: why a downloaded program gets a warning before it opens: its name is made to look like a document's or a video's ("invoice.pdf.exe")
        Reason::HiddenType => crate::i18n::t("Its name hides that it's a program"),
    }
}

/// File Properties' Safety line for `item`: the most telling thing known, and how to tell it.
/// `asking`: VirusTotal is being asked about it.
pub fn summary(item: &crate::model::Item, asking: bool) -> (Tone, String) {
    let Some(f) = item.safety.as_ref() else {
        if !queued(item.id) {
            return (Tone::Plain, "—".to_owned());
        }
        // i18n: File Properties → Safety, while the finished file is being looked at
        return (Tone::Plain, crate::i18n::t("Checking...").to_owned());
    };
    if let Some((_, w)) = warnings(item).first() {
        let tone = if w.is_danger() {
            Tone::Danger
        } else {
            Tone::Caution
        };
        return (tone, warning_text(w));
    }
    if let Some(m) = &f.mismatch {
        let text = disguise_text(m.real, &m.ext);
        let text = match &m.file {
            Some(file) => format!("{}: {text}", crate::i18n::isolate(&file.to_string_lossy())),
            None => text,
        };
        let tone = if m.is_danger() {
            Tone::Danger
        } else {
            Tone::Caution
        };
        return (tone, text);
    }
    if let Some(i) = f.flagged_inner()
        && let Some(v) = i.vt
    {
        return (
            Tone::Danger,
            format!(
                "{}: {}",
                crate::i18n::isolate(&i.path.to_string_lossy()),
                flagged_text(v.malicious, v.of)
            ),
        );
    }
    match f.vt {
        Some(v) if v.flagged() => (Tone::Danger, flagged_text(v.malicious, v.of)),
        Some(v) if v.clean() => (
            Tone::Good,
            crate::i18n::fmt(
                // i18n: File Properties → Safety: VirusTotal knows the file and none of the {total} antivirus engines flag it
                crate::i18n::t("No security vendor flags it (0 of {total})"),
                &[("total", &crate::i18n::integer(v.of as u64))],
            ),
        ),
        Some(_) => (
            Tone::Plain,
            // i18n: File Properties → Safety: VirusTotal has never seen this file (asked by its hash)
            crate::i18n::t("VirusTotal doesn't know this file").to_owned(),
        ),
        None if asking && vt_status() == VtStatus::BadKey => (
            Tone::Danger,
            // i18n: File Properties → Safety: VirusTotal refused the API key set in Options
            crate::i18n::t("VirusTotal refused the API key").to_owned(),
        ),
        None if asking => (
            Tone::Plain,
            // i18n: File Properties → Safety: VirusTotal is being asked about the file's hash
            crate::i18n::t("Asking VirusTotal...").to_owned(),
        ),
        None if !f.inner.is_empty() => (
            Tone::Plain,
            crate::i18n::fmt(
                // i18n: File Properties → Safety, for a folder download (a torrent): {n} programs and archives in it were checked and none is flagged
                &crate::i18n::tn(
                    f.inner.len() as u64,
                    "{n} program or archive inside, nothing flagged",
                    "{n} programs and archives inside, nothing flagged",
                ),
                &[("n", &crate::i18n::integer(f.inner.len() as u64))],
            ),
        ),
        None => (
            Tone::Plain,
            // i18n: File Properties → Safety: nothing is wrong with the file as far as DDM can tell, and it wasn't looked up on VirusTotal (the button beside does that)
            crate::i18n::t("Nothing unusual found").to_owned(),
        ),
    }
}

/// The list's Status for a finished download a warning stands against: said there, so it is
/// seen before Open; None for the others ("Complete").
pub fn status_note(item: &crate::model::Item) -> Option<String> {
    let f = item.safety.as_ref()?;
    if f.trusted {
        return None;
    }
    if f.mismatch.as_ref().is_some_and(|m| m.is_danger()) {
        // i18n: a finished download's status in the list: its file is a program named as something else (a video, a document)
        return Some(crate::i18n::t("Program in disguise").to_owned());
    }
    if f.vt.is_some_and(|v| v.flagged()) || f.flagged_inner().is_some() {
        // i18n: a finished download's status in the list: antivirus engines on VirusTotal flag its file
        return Some(crate::i18n::t("Flagged by VirusTotal").to_owned());
    }
    None
}

/// A hash as File Properties shows it in a narrow room: its start and end ("3f2a9c0d…e81d0b").
pub fn short_hash(h: &str, keep: usize) -> String {
    if h.len() <= keep * 2 + 1 {
        return h.to_owned();
    }
    format!("{}…{}", &h[..keep], &h[h.len() - keep..])
}
