//! What makes a downloaded program worth a word before it opens: VirusTotal's engines flag it, it
//! is a program in disguise, or it came from somewhere unusual for a program (an unencrypted
//! connection, a bare IP address, a site name in look-alike letters, a name that hides its
//! type). Pure: tested without files or a network.

use std::net::IpAddr;

use super::sniff::{self, Family};
use super::vt::Vt;
use super::{Facts, sniff::Content};

/// Why a program's source is unusual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// http:// or ftp://: anyone on the way could have changed it.
    Unencrypted,
    /// An IP address on the internet, not a site's name.
    BareAddress,
    /// The site's name is in other letters made to look like Latin ones (`xn--…`).
    LookAlike,
    /// Its name hides its type: a direction mark that turns `exe.pdf` around, or a document's or
    /// a video's extension before the program's (`invoice.pdf.exe`).
    HiddenType,
}

/// What the warning before Open says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    /// `malicious` of `of` engines flag it on VirusTotal.
    Flagged {
        malicious: u32,
        of: u32,
    },
    /// A program named as something else (`ext`: the name's extension).
    Disguised {
        real: Content,
        ext: String,
    },
    Unusual(Reason),
}

impl Warning {
    /// Flagged or disguised: told in red (the unusual sources in amber).
    pub fn is_danger(&self) -> bool {
        !matches!(self, Warning::Unusual(_))
    }
}

/// Whether `name` is a program by its extension (or its content, when known).
pub fn is_program(name: &str, content: Option<Content>) -> bool {
    sniff::family_of(name) == Some(Family::Program) || content.is_some_and(Content::is_program)
}

/// The files VirusTotal is asked about when the automatic check is on: programs and archives.
pub fn worth_asking(name: &str, content: Option<Content>) -> bool {
    matches!(
        sniff::family_of(name),
        Some(Family::Program | Family::Archive)
    ) || content.is_some_and(|c| c.is_program() || c == Content::Archive)
}

/// An address only this computer or its local network reaches: not unusual for a program
/// (a NAS, a router's firmware, a test server).
fn local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified()
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                // Unique local (fc00::/7) and link-local (fe80::/10).
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Why the source of a program named `name`, downloaded from `url`, is unusual (most telling
/// first); none for a usual one.
pub fn reasons(url: &url::Url, name: &str) -> Vec<Reason> {
    let mut out = Vec::new();
    if hides_type(name) {
        out.push(Reason::HiddenType);
    }
    let ip = match url.host() {
        Some(url::Host::Ipv4(v4)) => Some(IpAddr::V4(v4)),
        Some(url::Host::Ipv6(v6)) => Some(IpAddr::V6(v6)),
        _ => None,
    };
    let on_this_network = ip.is_some_and(local)
        || url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case("localhost"));
    if url
        .host_str()
        .is_some_and(|h| h.split('.').any(|l| l.starts_with("xn--")))
    {
        out.push(Reason::LookAlike);
    }
    if ip.is_some() && !on_this_network {
        out.push(Reason::BareAddress);
    }
    if matches!(url.scheme(), "http" | "ftp") && !on_this_network {
        out.push(Reason::Unencrypted);
    }
    out
}

/// A name made to hide that it is a program: a right-to-left or other direction control in it,
/// or a document's, a picture's, a sound's or a video's extension right before a program's.
pub fn hides_type(name: &str) -> bool {
    const CONTROLS: [char; 9] = [
        '\u{202A}', '\u{202B}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}', '\u{2068}',
        '\u{200E}', '\u{200F}',
    ];
    if name.chars().any(|c| CONTROLS.contains(&c)) {
        return true;
    }
    if sniff::family_of(name) != Some(Family::Program) {
        return false;
    }
    let stem = std::path::Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().trim_end().to_owned())
        .unwrap_or_default();
    matches!(
        sniff::family_of(&stem),
        Some(Family::Document | Family::Image | Family::Video | Family::Audio | Family::Text)
    )
}

/// The warning before opening the file `name` from `url`, as `facts` stand; none when it may
/// open without one. A program VirusTotal knows as clean needs no word about its source (the
/// file is the one it knows, however it came).
pub fn warning(name: &str, url: &url::Url, facts: &Facts) -> Option<Warning> {
    if let Some(m) = facts
        .mismatch
        .as_ref()
        .filter(|m| m.is_danger() && m.file.is_none())
    {
        return Some(Warning::Disguised {
            real: m.real,
            ext: m.ext.clone(),
        });
    }
    if let Some(Vt { malicious, of, .. }) = facts.vt.filter(|v| v.flagged()) {
        return Some(Warning::Flagged { malicious, of });
    }
    if is_program(name, facts.content) && !facts.vt.is_some_and(|v| v.clean()) {
        return reasons(url, name).first().copied().map(Warning::Unusual);
    }
    None
}
