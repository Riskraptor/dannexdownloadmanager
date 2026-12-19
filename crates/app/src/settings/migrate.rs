//! Settings an older DDM saved, read as this one means them: a list of browsers from before
//! one was known, the former default User-Agent, "No proxy" from when it meant the system's.

use super::*;

impl Settings {
    /// A list saved before a browser was known gets it, captured (as an unlisted browser
    /// already is, capture::CaptureRules::captures), so Options shows it.
    pub fn list_known_browsers(&mut self) {
        for b in BROWSERS {
            if !self.browsers.iter().any(|(n, _)| n == b) {
                self.browsers.push((b.to_owned(), true));
            }
        }
    }

    /// "No proxy" in a list saved before it meant a direct connection: while the browser's proxy
    /// was to be used (the default) those downloads followed the system's proxy, so the choice
    /// becomes "Use system settings", what it did. Once; from then on "No proxy" is the user's.
    pub fn keep_the_system_proxy(&mut self) {
        if !self.no_proxy_direct {
            if self.proxy_mode == 0 && self.proxy_from_browser {
                self.proxy_mode = 1;
            }
            self.no_proxy_direct = true;
        }
    }

    /// The User-Agent the user set for links added by hand; None: the automatic one (the
    /// default browser's, #668).
    pub fn own_user_agent(&self) -> Option<&str> {
        let ua = self.user_agent.trim();
        (!ua.is_empty() && ua != mdm_engine::agent::IE11_USER_AGENT).then_some(ua)
    }
}

/// A saved "User-Agent for manually added downloads": DDM's former default (Internet Explorer
/// 11's, before #668) or nothing is the automatic one (empty).
pub(super) fn automatic_agent<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let saved = String::deserialize(d)?;
    Ok(if saved.trim() == mdm_engine::agent::IE11_USER_AGENT {
        String::new()
    } else {
        saved
    })
}
