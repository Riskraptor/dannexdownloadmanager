//! A quality picked in the browser before DDM listed its own: the menu showed the page's own rows
//! at once (what its player said it has), and a click on one sends the app's key for it
//! (`VideoPick::want`: `v1080`, `audio`, `mp3-320`). Download File Info opens at once, saying it
//! is getting the address, and takes DDM's choice for that key once the look-up found the video
//! ([`Waiting::settled`]); one already found is taken at once.

use super::*;

/// A choice made in the browser: found ([`Picked`]), or waiting for its look-up ([`Waiting`]).
#[derive(Debug)]
pub enum Pick {
    Ready(Box<Picked>),
    Waiting(Box<Waiting>),
}

impl Pick {
    /// The page the choice's look-up was made for.
    pub fn address(&self) -> &str {
        match self {
            Pick::Ready(p) => &p.address,
            Pick::Waiting(w) => &w.address,
        }
    }

    /// The browser's context it came with.
    pub fn context(&self) -> &mdm_ipc::Command {
        match self {
            Pick::Ready(p) => &p.context,
            Pick::Waiting(w) => &w.context,
        }
    }
}

/// A choice by its key whose look-up still looks: Download File Info opens with it at once.
#[derive(Debug)]
pub struct Waiting {
    pub address: String,
    pub context: mdm_ipc::Command,
    /// The app's key for the row picked.
    pub want: String,
    found: Shared,
    info: InfoSlot,
    merge: bool,
    direct: Direct,
}

/// How a waiting choice's look-up ended without a video to take it from.
#[derive(Debug, PartialEq)]
pub enum Unsettled {
    /// A list of videos: Download video lists it (looked up again, in the window).
    List,
    /// Nothing this can download, or yt-dlp's error: in DDM's words.
    Failed(String),
}

impl Waiting {
    /// How it stands: None while the look-up looks; the choice once it found the video (the
    /// key's own, else the nearest, `choice_for`); why not otherwise.
    pub fn settled(&self) -> Option<Result<Picked, Unsettled>> {
        let found = lock(&self.found);
        let (video, choices) = match &*found {
            Found::Looking => return None,
            Found::Video(v, choices) => (v, choices),
            Found::List => return Some(Err(Unsettled::List)),
            Found::Failed(e) => {
                return Some(Err(Unsettled::Failed(failure(
                    e,
                    &self.context,
                    &self.address,
                ))));
            }
        };
        let Some(at) = choice_for(choices, &self.want) else {
            return Some(Err(Unsettled::Failed(
                crate::i18n::t("No video this can download on that page").into(),
            )));
        };
        Some(Ok(Picked {
            address: self.address.clone(),
            context: self.context.clone(),
            choice: choices[at].clone(),
            video: video.clone(),
            info: self.info.clone(),
            merge: self.merge,
            direct: lock_direct(&self.direct).clone(),
        }))
    }

    /// The file's type the key names, before the choice is known (Download File Info's name
    /// while it waits): `mp4` for a picture, the sound's own conversion's, `m4a` for the
    /// original sound (most often so; the choice's own replaces it).
    pub fn ext_guess(&self) -> &'static str {
        match self.want.as_str() {
            w if w.starts_with("mp3-") => "mp3",
            "opus" => "opus",
            "flac" => "flac",
            "audio" => "m4a",
            _ => "mp4",
        }
    }
}

/// The place in `choices` of the one keyed `want`; else, for a picture's height DDM doesn't
/// offer, the highest below it (or the lowest above, when there is none below); for a sound's
/// conversion DDM doesn't offer (no ffmpeg), the original sound. None when nothing fits.
pub fn choice_for(choices: &[Choice], want: &str) -> Option<usize> {
    let keys: Vec<Option<String>> = choices.iter().map(Choice::key).collect();
    if let Some(at) = keys.iter().position(|k| k.as_deref() == Some(want)) {
        return Some(at);
    }
    let height = |k: &Option<String>| {
        k.as_deref()
            .and_then(|k| k.strip_prefix('v'))
            .and_then(|h| h.parse::<u32>().ok())
    };
    if let Some(h) = want.strip_prefix('v').and_then(|h| h.parse::<u32>().ok()) {
        let below = keys
            .iter()
            .enumerate()
            .filter_map(|(i, k)| height(k).filter(|x| *x <= h).map(|x| (x, i)))
            .max()
            .map(|(_, i)| i);
        let above = || {
            keys.iter()
                .enumerate()
                .filter_map(|(i, k)| height(k).map(|x| (x, i)))
                .min()
                .map(|(_, i)| i)
        };
        return below.or_else(above);
    }
    keys.iter().position(|k| k.as_deref() == Some("audio"))
}

/// yt-dlp's error `e` for a look-up of `address` with the browser's `context`, as the Download
/// video window says it: whose cookies it had (#229: the extension's, or those of the browser
/// Options names), YouTube's own streaming alone said so.
pub(super) fn failure(e: &str, context: &mdm_ipc::Command, address: &str) -> String {
    let sent = context
        .cookies
        .as_deref()
        .is_some_and(|c| !c.trim().is_empty());
    let store = (!sent).then(mdm_tools::proc::browser_cookies).flatten();
    crate::videodlg::sabr_lookup_error(e, context.youtube.as_ref())
        .unwrap_or_else(|| crate::videodlg::plain_lookup_error(e, sent, store.as_ref(), address))
}

impl Lookups {
    /// The choice `pick` made in the browser, if it fits its look-up ([`Lookups::pick`]'s
    /// checks): by its place in DDM's list, or by its key (`want`) once found; by its key while
    /// the look-up still looks, waiting for it ([`Waiting`]). Taken once: the look-up is
    /// forgotten here then (its thread goes on for the waiting choice).
    pub fn take(&mut self, pick: &mdm_ipc::VideoPick, private: bool, now: Instant) -> Option<Pick> {
        self.prune(now);
        let s = self.searches.get(&pick.token)?;
        if s.context.private != private || s.store_id != store(&pick.store_id) {
            return None;
        }
        let want = pick.want.as_deref().filter(|w| !w.is_empty());
        let at = match (&*lock(&s.found), want) {
            (Found::Video(_, choices), Some(w)) => Some(choice_for(choices, w)?),
            (Found::Video(..), None) => Some(pick.choice),
            (Found::Looking, Some(_)) => None,
            _ => return None,
        };
        let Some(at) = at else {
            let s = self.searches.remove(&pick.token)?;
            return Some(Pick::Waiting(Box::new(Waiting {
                address: s.address,
                context: s.context,
                want: want.unwrap_or_default().to_owned(),
                found: s.found,
                info: s.info,
                merge: s.merge,
                direct: s.direct,
            })));
        };
        self.pick(
            &mdm_ipc::VideoPick {
                choice: at,
                want: None,
                ..pick.clone()
            },
            private,
            now,
        )
        .map(|p| Pick::Ready(Box::new(p)))
    }
}

#[cfg(test)]
#[path = "early_tests.rs"]
mod tests;
