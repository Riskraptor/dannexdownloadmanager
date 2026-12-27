//! The cards of torrents DDM has or knows by name, each read once: of one in the list, from the
//! .torrent kept for it (its files, whether it is private), beside the window; of one in Watch
//! later, from its name.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use super::Card;

/// The most cards held.
const HELD: usize = 500;
/// A .torrent that wasn't there is looked for again after this.
const AGAIN: Duration = Duration::from_secs(30);

enum State {
    Reading,
    Here(Arc<Card>),
    Gone(Instant),
}

static CARDS: LazyLock<Mutex<HashMap<String, State>>> = LazyLock::new(Default::default);

fn cards() -> std::sync::MutexGuard<'static, HashMap<String, State>> {
    let mut cards = CARDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if cards.len() > HELD {
        cards.clear();
    }
    cards
}

/// The card of the list's torrent `hash`. None: it is being read (the window is drawn again), or
/// its .torrent is gone.
pub fn of_torrent(ctx: &egui::Context, hash: &str) -> Option<Arc<Card>> {
    let mut cards = cards();
    match cards.get(hash) {
        Some(State::Here(c)) => return Some(c.clone()),
        Some(State::Reading) => return None,
        Some(State::Gone(at)) if at.elapsed() < AGAIN => return None,
        _ => {}
    }
    cards.insert(hash.to_owned(), State::Reading);
    drop(cards);
    let (hash, ctx) = (hash.to_owned(), ctx.clone());
    crate::launch::spawn("film-names", move || {
        let read = crate::torrents::read_torrent(&hash)
            .and_then(|b| mdm_torrent::contents_from_bytes(&b).ok());
        let state = match read {
            Some(t) => State::Here(Arc::new(Card::of(&t.name, &t.files, t.private))),
            None => State::Gone(Instant::now()),
        };
        self::cards().insert(hash, state);
        ctx.request_repaint();
    });
    None
}

/// Whether a torrent known by its link alone may be asked about: a magnet link's, found by
/// anyone, or the Internet Archive's. Another .torrent's address may be a private one's.
pub fn open_link(link: &str) -> bool {
    let link = link.trim();
    if mdm_torrent::Source::magnet(link).is_some() {
        return true;
    }
    url::Url::parse(link).is_ok_and(|u| {
        u.host_str()
            .is_some_and(|h| h == "archive.org" || h.ends_with(".archive.org"))
    })
}

/// The card of a torrent known by its name alone, a video's.
pub fn of_name(name: &str) -> Arc<Card> {
    // No hash has a colon in it.
    let at = format!("name:{name}");
    let mut cards = cards();
    if let Some(State::Here(c)) = cards.get(&at) {
        return c.clone();
    }
    let card = Arc::new(Card::named(name));
    cards.insert(at, State::Here(card.clone()));
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torrent_that_may_be_private_is_not_asked_about() {
        assert!(open_link("magnet:?xt=urn:btih:ab&dn=Sintel"));
        assert!(open_link(
            "https://archive.org/download/Sintel/Sintel_archive.torrent"
        ));
        for link in [
            "http://127.0.0.1:9117/dl/site/?path=x",
            "https://tracker.example/1.torrent",
            "https://notarchive.org/1.torrent",
            "https://archive.org.example/1.torrent",
            "",
        ] {
            assert!(!open_link(link), "{link}");
        }
    }
}
