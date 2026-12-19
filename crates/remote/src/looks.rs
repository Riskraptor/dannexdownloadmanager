//! Posts a paired device shared (`POST /api/share`, a social site's post the app looks up with no
//! window): each look-up has an id, given to the device in the share's answer (`look`), which
//! it follows with `GET /api/share/{look}` until the app says what it found
//! ([`crate::Remote::post_looked`]; `event: post` to that device then too). Only the device that
//! shared a post hears about it. Kept in memory only: after DDM closes, a look-up is unknown
//! (`404 no-such-look`: it ended with DDM, nothing was added). What comes of a torrent a device
//! sent, whose files DDM reads before it adds it, is said the same way.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use mdm_ipc::phone::{PostLook, PostState};

/// A look-up is kept this long after it began (the helpers take at most a few minutes).
const KEPT: Duration = Duration::from_secs(3600);
/// At most this many at once (the oldest go first).
const MAX: usize = 256;

struct Entry {
    device: String,
    at: Instant,
    look: PostLook,
}

#[derive(Default)]
pub struct Looks {
    map: HashMap<String, Entry>,
}

impl Looks {
    /// A new look-up for device `device`, looking: its id.
    pub fn start(&mut self, device: &str) -> String {
        self.prune();
        let mut id = crate::sent::random_hex(8);
        while self.map.contains_key(&id) {
            id = crate::sent::random_hex(8);
        }
        self.map.insert(
            id.clone(),
            Entry {
                device: device.to_owned(),
                at: Instant::now(),
                look: PostLook {
                    look: id.clone(),
                    state: PostState::Looking,
                    ..Default::default()
                },
            },
        );
        id
    }

    /// Look-up `id` as device `device` may see it (another device's is unknown to it).
    pub fn get(&self, device: &str, id: &str) -> Option<PostLook> {
        self.map
            .get(id)
            .filter(|e| e.device == device)
            .map(|e| e.look.clone())
    }

    /// What look-up `look.look` found: the device to tell, None when it is unknown (forgotten,
    /// or from before DDM started). A look-up that ended keeps its first answer; one found with
    /// more to come (`PostLook::more`) takes the next.
    pub fn end(&mut self, look: PostLook) -> Option<String> {
        let e = self.map.get_mut(&look.look)?;
        if e.look.state != PostState::Looking && !e.look.more {
            return None;
        }
        e.look = look;
        Some(e.device.clone())
    }

    /// Look-up `id` is not one after all (the app took the share as no post).
    pub fn forget(&mut self, id: &str) {
        self.map.remove(id);
    }

    fn prune(&mut self) {
        self.map.retain(|_, e| e.at.elapsed() < KEPT);
        while self.map.len() >= MAX {
            let Some(oldest) = self
                .map
                .iter()
                .min_by_key(|(_, e)| e.at)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.map.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdm_ipc::phone::PostReason;

    /// A look-up is its device's alone, ends once, and is forgotten when it is no post.
    #[test]
    fn a_look_up_is_its_devices_and_ends_once() {
        let mut l = Looks::default();
        let id = l.start("phone");
        assert_eq!(l.get("phone", &id).unwrap().state, PostState::Looking);
        assert_eq!(l.get("phone", &id).unwrap().look, id);
        assert!(l.get("tablet", &id).is_none(), "another device's");
        let found = PostLook {
            look: id.clone(),
            state: PostState::Found,
            items: 3,
            photos: 2,
            videos: 1,
            started: true,
            ..Default::default()
        };
        assert_eq!(l.end(found.clone()).as_deref(), Some("phone"));
        assert_eq!(l.get("phone", &id).unwrap(), found);
        // Its first answer stays.
        let again = PostLook {
            look: id.clone(),
            state: PostState::Failed,
            reason: Some(PostReason::Error),
            ..Default::default()
        };
        assert_eq!(l.end(again), None);
        assert_eq!(l.get("phone", &id).unwrap(), found);
        // Unknown ones.
        assert_eq!(
            l.end(PostLook {
                look: "nope".into(),
                ..Default::default()
            }),
            None
        );
        let other = l.start("phone");
        l.forget(&other);
        assert!(l.get("phone", &other).is_none());
    }

    /// What was found first, with more to come, is told, then the whole post; then no more.
    #[test]
    fn a_look_up_found_in_turns_takes_its_whole_answer() {
        let mut l = Looks::default();
        let id = l.start("phone");
        let first = PostLook {
            look: id.clone(),
            state: PostState::Found,
            items: 2,
            photos: 2,
            started: true,
            more: true,
            ..Default::default()
        };
        assert_eq!(l.end(first.clone()).as_deref(), Some("phone"));
        assert_eq!(l.get("phone", &id).unwrap(), first);
        let whole = PostLook {
            items: 3,
            videos: 1,
            more: false,
            ..first.clone()
        };
        assert_eq!(l.end(whole.clone()).as_deref(), Some("phone"));
        assert_eq!(l.get("phone", &id).unwrap(), whole);
        assert_eq!(l.end(first), None, "ended");
        assert_eq!(l.get("phone", &id).unwrap(), whole);
    }

    /// No more than [`MAX`] are kept: the oldest go.
    #[test]
    fn the_oldest_go_first() {
        let mut l = Looks::default();
        let first = l.start("phone");
        // Older than every other (they may share an instant among themselves).
        std::thread::sleep(Duration::from_millis(5));
        for _ in 0..MAX {
            l.start("phone");
        }
        assert!(l.map.len() <= MAX);
        assert!(l.get("phone", &first).is_none());
    }
}
