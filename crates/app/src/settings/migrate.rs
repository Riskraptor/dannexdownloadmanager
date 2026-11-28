//! Settings an older DDM saved, read as this one means them: a list of browsers from before
//! one was known, the former default User-Agent.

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
