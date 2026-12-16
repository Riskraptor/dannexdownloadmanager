//! What the browser's own requests carried and read, handed over with a download or a stream
//! ([`crate::Command::headers`], [`crate::Command::manifests`], [`crate::Command::cookie_jar`],
//! [`crate::Command::stream_keys`]).

use serde::{Deserialize, Serialize};

/// A stream's manifest or playlist as the browser's page read it
/// ([`Command::manifests`](crate::Command::manifests)): the address asked, where it ended up after
/// redirects (`base`, which its own addresses are relative to; empty: the same), and its text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct StreamManifest {
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub base: String,
    pub text: String,
}

/// A header the browser's own request carried ([`Command::headers`](crate::Command::headers)).
/// Its value is never shown (`Debug` hides it): it may sign the person in.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct BrowserHeader {
    pub name: String,
    pub value: String,
}

impl std::fmt::Debug for BrowserHeader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: (hidden)", self.name)
    }
}

/// The most headers kept from one request, and the longest value.
const HEADERS_MAX: usize = 24;
const HEADER_VALUE_MAX: usize = 8192;

/// Headers DDM sets itself, or that belong to one connection or one request only: never taken
/// from the browser (the Referer, the cookies and the User-Agent come apart; `Range` and the
/// cache's questions are DDM's own; `Sec-*` and `Proxy-*` are the browser's).
const NOT_KEPT: &[&str] = &[
    "accept-encoding",
    "connection",
    "content-length",
    "content-type",
    "cookie",
    "cookie2",
    "expect",
    "host",
    "if-match",
    "if-modified-since",
    "if-none-match",
    "if-range",
    "if-unmodified-since",
    "keep-alive",
    "priority",
    "purpose",
    "range",
    "referer",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "upgrade-insecure-requests",
    "user-agent",
    "x-client-data",
];

impl BrowserHeader {
    /// Of the headers the browser sent, those DDM's requests may carry: a name HTTP allows and
    /// none of [`NOT_KEPT`], `Sec-*` or `Proxy-*`, a value without a line break, the first of a
    /// name only, [`HEADERS_MAX`] at most.
    pub fn kept(list: Vec<BrowserHeader>) -> Vec<BrowserHeader> {
        let token = |n: &str| {
            !n.is_empty()
                && n.len() <= 100
                && n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
        };
        let mut out: Vec<BrowserHeader> = Vec::new();
        for h in list {
            let lower = h.name.to_ascii_lowercase();
            let usable = token(&h.name)
                && !NOT_KEPT.contains(&lower.as_str())
                && !lower.starts_with("sec-")
                && !lower.starts_with("proxy-")
                && h.value.len() <= HEADER_VALUE_MAX
                && !h.value.contains(['\r', '\n', '\0'])
                && !out.iter().any(|o| o.name.eq_ignore_ascii_case(&h.name));
            if usable && out.len() < HEADERS_MAX {
                out.push(h);
            }
        }
        out
    }

    /// The pairs of `list`, as DDM's requests take them.
    pub fn pairs(list: &[BrowserHeader]) -> Vec<(String, String)> {
        list.iter()
            .map(|h| (h.name.clone(), h.value.clone()))
            .collect()
    }
}

/// A stream's key as the browser's page got it
/// ([`Command::stream_keys`](crate::Command::stream_keys)): its address (as the playlist names
/// it, resolved), its 16 bytes in hex, and the media playlist it locks (`list`, its address;
/// empty: any that names the address). A site may name one key address in every song's playlist
/// while each song has a key of its own: such a key is the one song's only.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct StreamKey {
    pub url: String,
    pub key: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub list: String,
}

/// One cookie as the browser keeps it (`cookies.getAll`'s fields, under the extension's names
/// too: `hostOnly`, `expirationDate`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct BrowserCookie {
    pub name: String,
    pub value: String,
    /// `.youtube.com` (sent to its subdomains too) or a host name.
    pub domain: String,
    /// Sent to `domain` itself only, never its subdomains.
    #[serde(alias = "hostOnly")]
    pub host_only: bool,
    pub path: String,
    /// Sent over HTTPS only.
    pub secure: bool,
    /// When it expires, in seconds since 1970; none: when the browser closes.
    #[serde(alias = "expirationDate")]
    pub expires: Option<f64>,
}
