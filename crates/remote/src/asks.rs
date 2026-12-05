//! Files the person is asked about before they come (Options → Remote → Files and reach: a very
//! large file, or one that would leave its drive nearly full; the app decides which). The phone's
//! `POST /api/upload` waits a few seconds for the answer, then hears `503 waiting-for-ok` and
//! posts again later (or at once on `event: upload-answer`); taken, it goes; refused, it hears
//! `403 refused` for a while. Kept in memory only: a question left unanswered when DDM closes is
//! asked again when the phone posts again.

use std::time::{Duration, Instant};

/// A refused file is refused this long, an accepted one taken this long (the phone posts again
/// after its wait), a question left unanswered asked this long.
const ANSWER_KEPT: Duration = Duration::from_secs(30 * 60);
const ASKED_KEPT: Duration = Duration::from_secs(24 * 3600);

/// Why the person is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// A very large file.
    Large,
    /// It would leave its drive nearly full.
    NearlyFull,
}

impl Why {
    /// As the app's answer says it (`UploadPlace.confirm`).
    pub fn parse(s: &str) -> Option<Why> {
        match s {
            "large" => Some(Why::Large),
            "nearly-full" => Some(Why::NearlyFull),
            _ => None,
        }
    }
}

/// A question about one file.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub id: String,
    /// The device's id and name as paired.
    pub device: String,
    pub device_name: String,
    pub name: String,
    pub folder: Option<String>,
    pub size: u64,
    /// The free space where it would go.
    pub free: Option<u64>,
    /// The folder it would go to (its name only).
    pub into: String,
    pub why: Why,
    /// Taken (true) or refused; None while not answered.
    pub answer: Option<bool>,
    at: Instant,
}

#[derive(Default)]
pub struct Asks {
    list: Vec<Ask>,
}

impl Asks {
    fn prune(&mut self) {
        self.list.retain(|a| {
            let kept = if a.answer.is_some() {
                ANSWER_KEPT
            } else {
                ASKED_KEPT
            };
            a.at.elapsed() < kept
        });
    }

    /// The question about `name` (in `folder`) of `size` bytes from `device`, if one was asked.
    pub fn find(
        &mut self,
        device: &str,
        name: &str,
        folder: Option<&str>,
        size: u64,
    ) -> Option<Ask> {
        self.prune();
        self.list
            .iter()
            .find(|a| {
                a.device == device
                    && a.name == name
                    && a.folder.as_deref() == folder
                    && a.size == size
            })
            .cloned()
    }

    /// Ask about a file (once: the same file again is the same question): its id.
    #[allow(clippy::too_many_arguments)]
    pub fn ask(
        &mut self,
        (device, device_name): (&str, &str),
        name: &str,
        folder: Option<&str>,
        size: u64,
        free: Option<u64>,
        into: &str,
        why: Why,
    ) -> String {
        if let Some(a) = self.find(device, name, folder, size) {
            return a.id;
        }
        let id = crate::sent::random_hex(6);
        self.list.push(Ask {
            id: id.clone(),
            device: device.to_owned(),
            device_name: device_name.to_owned(),
            name: name.to_owned(),
            folder: folder.map(str::to_owned),
            size,
            free,
            into: into.to_owned(),
            why,
            answer: None,
            at: Instant::now(),
        });
        id
    }

    /// Question `id`.
    pub fn get(&mut self, id: &str) -> Option<Ask> {
        self.prune();
        self.list.iter().find(|a| a.id == id).cloned()
    }

    /// The person answered question `id`: the question, now answered.
    pub fn answer(&mut self, id: &str, ok: bool) -> Option<Ask> {
        let a = self
            .list
            .iter_mut()
            .find(|a| a.id == id && a.answer.is_none())?;
        a.answer = Some(ok);
        a.at = Instant::now();
        Some(a.clone())
    }

    /// The questions not answered yet, oldest first.
    pub fn pending(&mut self) -> Vec<Ask> {
        self.prune();
        self.list
            .iter()
            .filter(|a| a.answer.is_none())
            .cloned()
            .collect()
    }

    /// Device `device` cancelled or was unpaired: its questions go.
    pub fn drop_device(&mut self, device: &str) {
        self.list.retain(|a| a.device != device);
    }

    /// A taken file has started: its question is done.
    pub fn done(&mut self, id: &str) {
        self.list.retain(|a| a.id != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asked_once_answered_once() {
        let mut a = Asks::default();
        let id = a.ask(
            ("d", "Pixel"),
            "movie.mkv",
            None,
            9 << 30,
            Some(1 << 40),
            "Video",
            Why::Large,
        );
        let again = a.ask(
            ("d", "Pixel"),
            "movie.mkv",
            None,
            9 << 30,
            None,
            "Video",
            Why::Large,
        );
        assert_eq!(id, again, "the same file: the same question");
        assert_eq!(a.pending().len(), 1);
        assert!(
            a.find("d", "movie.mkv", Some("x"), 9 << 30).is_none(),
            "another folder's"
        );
        assert!(
            a.find("e", "movie.mkv", None, 9 << 30).is_none(),
            "another device's"
        );
        let answered = a.answer(&id, false).unwrap();
        assert_eq!(answered.answer, Some(false));
        assert!(a.answer(&id, true).is_none(), "answered once");
        assert!(a.pending().is_empty());
        assert_eq!(
            a.find("d", "movie.mkv", None, 9 << 30).unwrap().answer,
            Some(false)
        );
        a.done(&id);
        assert!(a.find("d", "movie.mkv", None, 9 << 30).is_none());
        a.ask(("d", "Pixel"), "b", None, 1, None, "x", Why::NearlyFull);
        a.drop_device("d");
        assert!(a.pending().is_empty());
        assert_eq!(Why::parse("nearly-full"), Some(Why::NearlyFull));
        assert_eq!(Why::parse("?"), None);
    }
}
