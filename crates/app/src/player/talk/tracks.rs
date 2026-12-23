//! The sound track and the subtitles the person chose, remembered by their language for the show
//! (or the film): its next episode, and the next time, start with them.

use super::*;

/// The id of what is asked when the person changed one: the file's tracks, the chosen ones marked.
pub(super) const TRACKS: u64 = 102;

/// What a file's chosen tracks are remembered by: its show's name for an episode, else the file.
pub(in crate::app::player) fn group_of(e: &Entry) -> String {
    use crate::library::{MediaWhat, what_of};
    match what_of(Path::new(&e.name)) {
        MediaWhat::Episode { show, .. } => format!("s:{}", show.to_lowercase()),
        _ => e.key.clone(),
    }
}

/// The chosen track of `kind` ("audio", "sub") in the player's `list`: its language, "" when it
/// doesn't say. None: none is chosen.
fn chosen(list: &Value, kind: &str) -> Option<String> {
    list.as_array()?
        .iter()
        .find(|t| t["type"] == kind && t["selected"] == true)
        .map(|t| t["lang"].as_str().unwrap_or_default().to_ascii_lowercase())
}

impl Talk<'_> {
    /// The person changed `what`: the tracks are asked for, to know which it is now.
    pub(super) fn ask_tracks(&mut self, what: Cause) -> String {
        self.choosing = Some(what);
        ipc::command(&[json!("get_property"), json!("track-list")], Some(TRACKS))
    }

    /// The file's tracks: the one the person just chose is remembered, and the player's next
    /// files start with its language too, whatever tracks they have.
    pub(super) fn tracks_said(&mut self, list: &Value) -> Option<String> {
        let what = self.choosing.take()?;
        let group = group_of(self.entry(self.heard.current?)?);
        let mut first = None;
        match what {
            // A sound track that doesn't say its language can't be found again in the next file.
            Cause::Sound => {
                let lang = chosen(list, "audio").filter(|l| !l.is_empty())?;
                first = Some(("alang", lang.clone()));
                self.chosen.sound = lang;
            }
            Cause::Subtitles => match chosen(list, "sub") {
                None => self.chosen.subs = memory::NO_SUBS.to_owned(),
                Some(lang) => {
                    self.chosen.subs = lang;
                    let all = args::subtitles_first(&self.chosen, crate::i18n::code());
                    first = Some(("slang", all));
                }
            },
            _ => return None,
        }
        self.chosen.at = super::now();
        self.mem.choose(&group, self.chosen.clone());
        first.map(|(name, list)| {
            ipc::command(&[json!("set_property"), json!(name), json!(list)], None)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_show_shares_its_choice_and_a_film_has_its_own() {
        let e = |name: &str, key: &str| Entry {
            from: From::Disk(PathBuf::from(name)),
            name: name.to_owned(),
            key: key.to_owned(),
            video: true,
            subs: Vec::new(),
        };
        let one = group_of(&e("Night.Garden.S01E01.1080p.mkv", "t:a:1"));
        assert_eq!(one, group_of(&e("Night Garden - S02E05.mkv", "f:x")));
        assert_eq!(group_of(&e("Sintel.2010.mkv", "t:b:0")), "t:b:0");
    }

    fn night_garden() -> Plan {
        Plan {
            item: 0,
            label: "Night Garden".to_owned(),
            entries: vec![Entry {
                from: From::Disk(PathBuf::from("Night.Garden.S01E01.mkv")),
                name: "Night.Garden.S01E01.mkv".to_owned(),
                key: "f:night".to_owned(),
                video: true,
                subs: Vec::new(),
            }],
            start: 0,
            torrent: None,
            watch: None,
            remote: None,
        }
    }

    /// The subtitles DDM shows itself at a film's first picture are nobody's change: the stop
    /// after them is still the film's start, with the usual wait.
    #[test]
    fn its_own_subtitles_are_no_change() {
        let plan = night_garden();
        let targets = ["film".to_owned()];
        let subs = [Vec::new()];
        let mut mem = memory::Memory::default();
        let (picks, _picked) = tokio::sync::mpsc::unbounded_channel();
        let mut t = Talk::new(
            &plan,
            &[],
            &targets,
            &subs,
            &mut mem,
            Tuning::default(),
            std::time::Instant::now(),
            None,
            memory::Tracks::default(),
        );
        let says = |t: &mut Talk<'_>, id, v| t.heard_now(ipc::Msg::Property(id, v), &picks);
        says(&mut t, PLAYING, json!("film"));
        says(&mut t, SOUND, json!(1));
        says(&mut t, SUBTITLES, json!(1));
        says(&mut t, POSITION, json!(60.0));
        says(&mut t, POSITION, json!(60.1));
        t.opened = std::time::Instant::now().checked_sub(STARTS_WITH * 2);
        t.given.own = Some(std::time::Instant::now());
        assert_eq!(says(&mut t, SUBTITLES, json!(3)), None);
        says(&mut t, PAUSED_FOR_CACHE, json!(true));
        assert_eq!(t.patience.waits_for(), Some(Cause::Start));
        says(&mut t, PAUSED_FOR_CACHE, json!(false));
        assert_eq!((t.heard.measured.changes, t.heard.measured.stalls), (0, 0));
        // The person's own, later.
        assert!(says(&mut t, SUBTITLES, json!(1)).is_some());
        assert_eq!(t.heard.measured.changes, 1);
    }

    /// What a film starts with isn't the person's choice, however soon it starts: the player's
    /// first word of its tracks comes after its picture then. Its subtitles come by themselves,
    /// and the show isn't remembered as wanting none; what the person changes later is kept.
    #[test]
    fn what_a_film_starts_with_is_not_chosen() {
        let plan = night_garden();
        let targets = ["film".to_owned()];
        let subs = [Vec::new()];
        let mut mem = memory::Memory::default();
        let (picks, _picked) = tokio::sync::mpsc::unbounded_channel();
        let mut t = Talk::new(
            &plan,
            &[],
            &targets,
            &subs,
            &mut mem,
            Tuning::default(),
            std::time::Instant::now(),
            None,
            memory::Tracks::default(),
        );
        let says = |t: &mut Talk<'_>, id, v| t.heard_now(ipc::Msg::Property(id, v), &picks);
        says(&mut t, PLAYING, json!("film"));
        says(&mut t, POSITION, json!(60.0));
        assert!(!t.loaded, "the place it is resumed at, no picture yet");
        says(&mut t, POSITION, json!(60.1));
        assert!(t.loaded, "its picture came");
        // Both long after it, as on a computer with much to do.
        t.opened = std::time::Instant::now().checked_sub(STARTS_WITH * 2);
        says(&mut t, SOUND, json!(1));
        says(&mut t, SUBTITLES, json!(false));
        assert!(!t.given.chosen && t.choosing.is_none());
        // The next ones are changes: not those of the moment it starts, the person's later.
        t.opened = Some(std::time::Instant::now());
        says(&mut t, SUBTITLES, json!(1));
        assert!(!t.given.chosen && t.choosing.is_none());
        t.opened = std::time::Instant::now().checked_sub(STARTS_WITH * 2);
        let asked = says(&mut t, SUBTITLES, json!(false)).expect("its tracks are asked for");
        assert!(asked.contains("track-list") && t.given.chosen);
        t.tracks_said(&json!([{"type": "sub", "selected": false, "lang": "en"}]));
        drop(t);
        assert_eq!(mem.tracks["s:night garden"].subs, memory::NO_SUBS);
    }

    #[test]
    fn the_chosen_tracks_are_read_by_their_language() {
        let list = json!([
            {"type": "video", "selected": true},
            {"type": "audio", "selected": false, "lang": "eng"},
            {"type": "audio", "selected": true, "lang": "JPN"},
            {"type": "sub", "selected": false, "lang": "eng"},
        ]);
        assert_eq!(chosen(&list, "audio").as_deref(), Some("jpn"));
        assert_eq!(chosen(&list, "sub"), None);
    }
}
