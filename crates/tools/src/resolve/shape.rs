//! What a picture's quality is called: its shorter side. A phone's upright 1080 × 1920 is 1080p,
//! as a film's 1920 × 1080 is, and as the sites themselves call both; by its height alone it was
//! "1920p", and "up to 1080p" took the copy of 608 × 1080.

use super::*;

impl Format {
    /// The number of its "…p".
    pub fn lines(&self) -> Option<u32> {
        let height = self.height?;
        Some(
            self.width
                .filter(|w| *w > 0)
                .map_or(height, |w| w.min(height)),
        )
    }
}

/// What the pictures `height` lines high of `v` are called.
pub(super) fn called(v: &Video, height: u32) -> u32 {
    v.formats
        .iter()
        .filter(|f| f.video && f.height == Some(height))
        .filter_map(Format::lines)
        .min()
        .unwrap_or(height)
}

/// The most lines a pick takes (`bv*[height<=1080]`).
fn at_most(selector: &str) -> Option<u32> {
    let after = selector.split_once("[height<=")?.1;
    after.split_once(']')?.0.parse().ok()
}

/// `selector` with each pick of at most so many lines tried first among the upright pictures
/// called so: higher than that, and no wider. No picture lying down is both. Every download's
/// selector goes through it, those of lists, subscriptions and phones and the saved ones of older
/// versions too.
pub fn upright_first(selector: &str) -> String {
    selector
        .split('/')
        .flat_map(|alt| match at_most(alt) {
            Some(n) if !alt.contains("[width") => {
                let upright = format!("[height>{n}][width<={n}]");
                vec![
                    alt.replacen(&format!("[height<={n}]"), &upright, 1),
                    alt.to_owned(),
                ]
            }
            _ => vec![alt.to_owned()],
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// The nearest quality to the one `selector` asks for, when the page doesn't offer that:
/// - a choice from the window (`bv*[height=1080]+ba/b[height=1080]`; #94: the servers this PC
///   reaches don't serve it): the best below it;
/// - "up to 480p" (`bv*[height<=480]+ba`) of a video that has only more: the least above it.
///
/// Else the best video there is (a site may say no size at all), always a video: `b` alone would
/// take a sound-only format when no video is left (live 2026-11-05). None when the choice names
/// no height.
pub(crate) fn relaxed(selector: &str) -> Option<String> {
    let any = format!("{}/bv*", stereo_first(&files_first("bv*+ba")));
    if selector.contains("[height=") {
        let below = selector.replace("[height=", "[height<=");
        return Some(format!("{below}/{any}"));
    }
    let n = at_most(selector)?;
    let above = format!("w[height>{n}]");
    Some(if selector.contains('+') {
        let joined = stereo_first(&format!("wv*[height>{n}]+ba"));
        format!("{joined}/{above}/{any}")
    } else {
        // (Without ffmpeg: nothing to join.)
        format!("{above}/b/bv*")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Short as YouTube offers it: upright, its picture and sound apart, one small file whole.
    const SHORT: &str = r#"{"title": "A Short", "duration": 30, "formats": [
        {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "filesize": 10},
        {"format_id": "18", "ext": "mp4", "width": 360, "height": 640, "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "filesize": 60},
        {"format_id": "135", "ext": "mp4", "width": 480, "height": 854, "vcodec": "avc1.4d401f", "acodec": "none", "filesize": 90},
        {"format_id": "h1", "ext": "mp4", "width": 608, "height": 1080, "vcodec": "avc1.4d401f", "acodec": "none", "filesize": 120},
        {"format_id": "136", "ext": "mp4", "width": 720, "height": 1280, "vcodec": "avc1.4d401f", "acodec": "none", "filesize": 200},
        {"format_id": "248", "ext": "webm", "width": 1080, "height": 1920, "vcodec": "vp9", "acodec": "none", "filesize": 300},
        {"format_id": "137", "ext": "mp4", "width": 1080, "height": 1920, "vcodec": "avc1.640028", "acodec": "none", "filesize": 400},
        {"format_id": "313", "ext": "webm", "width": 2160, "height": 3840, "vcodec": "vp9", "acodec": "none", "filesize": 900}]}"#;

    /// `text` as a page is read, each of its formats at an address.
    fn page(text: &str) -> serde_json::Value {
        let mut page: serde_json::Value = serde_json::from_str(text).unwrap();
        for f in page["formats"].as_array_mut().unwrap() {
            let at = format!("https://v.example/{}", f["format_id"].as_str().unwrap());
            f["url"] = at.into();
            f["protocol"] = "https".into();
        }
        page
    }

    /// The ids `selector` takes of the page `text`, after all a run does to it.
    fn taken(text: &str, selector: &str) -> Option<String> {
        let selector = stereo_first(&files_first(&upright_first(selector)));
        select(&page(text), &selector).expect("DDM decides").ids()
    }

    #[test]
    fn an_upright_video_is_called_by_its_width() {
        let v = parse(SHORT.as_bytes()).unwrap();
        let rows = choices(&v, true);
        let row = |i: usize| (rows[i].label.as_str(), rows[i].key());
        assert_eq!(row(0), ("2160p MP4", Some("v3840".into())));
        assert_eq!(
            row(1),
            ("1080p MP4", Some("v1920".into())),
            "the row is its own height's"
        );
        assert_eq!(row(2).0, "720p MP4");
        assert_eq!(row(3).0, "608p MP4");
        assert_eq!(taken(SHORT, &rows[1].selector).as_deref(), Some("137+140"));
        // The choice for televisions: 1080p at most, by the same name.
        let c = compatible(&v, true).expect("the best is another kind");
        assert!(c.label.ends_with("1080p MP4"), "{}", c.label);
        assert_eq!(taken(SHORT, &c.selector).as_deref(), Some("137+140"));
        assert!(
            more(&v, true)
                .iter()
                .any(|c| c.label.starts_with("1080p H.264"))
        );
        // A width the site doesn't give, or gives as nothing: the height, as ever.
        let odd = br#"{"title": "t", "formats": [
            {"format_id": "a", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "mp4a"},
            {"format_id": "b", "ext": "mp4", "width": 0, "height": 1080, "vcodec": "avc1", "acodec": "mp4a"}]}"#;
        let labels: Vec<String> = choices(&parse(odd).unwrap(), false)
            .into_iter()
            .map(|c| c.label)
            .collect();
        assert_eq!(labels[..2], ["1080p MP4", "720p MP4"]);
    }

    #[test]
    fn up_to_a_quality_takes_the_upright_picture_called_so() {
        let up_to = |h: u32| format!("bv*[height<={h}]+ba/b[height<={h}]");
        assert_eq!(taken(SHORT, &up_to(1080)).as_deref(), Some("137+140"));
        assert_eq!(taken(SHORT, &up_to(720)).as_deref(), Some("136+140"));
        assert_eq!(taken(SHORT, &up_to(480)).as_deref(), Some("135+140"));
        assert_eq!(taken(SHORT, "b[height<=1080]").as_deref(), Some("18"));
        // One lying down is taken as before.
        let film = SHORT
            .replace(
                "\"width\": 1080, \"height\": 1920",
                "\"width\": 1920, \"height\": 1080",
            )
            .replace(
                "\"width\": 2160, \"height\": 3840",
                "\"width\": 3840, \"height\": 2160",
            )
            .replace(
                "\"width\": 720, \"height\": 1280",
                "\"width\": 1280, \"height\": 720",
            )
            .replace(
                "\"width\": 608, \"height\": 1080",
                "\"width\": 960, \"height\": 540",
            )
            .replace(
                "\"width\": 480, \"height\": 854",
                "\"width\": 854, \"height\": 480",
            )
            .replace(
                "\"width\": 360, \"height\": 640",
                "\"width\": 640, \"height\": 360",
            );
        assert_eq!(taken(&film, &up_to(1080)).as_deref(), Some("137+140"));
        assert_eq!(taken(&film, &up_to(480)).as_deref(), Some("135+140"));
        // What asks for no height, or for a width itself, is left alone.
        for same in [
            "bv*+ba/b",
            "ba",
            "137+140",
            "bv*[width<=1080][height<=1920]+ba",
            "b[height=720]",
        ] {
            assert_eq!(upright_first(same), same);
        }
    }

    #[test]
    fn nothing_at_or_below_takes_the_nearest_there_is() {
        let high = r#"{"title": "t", "formats": [
            {"format_id": "s", "ext": "m4a", "vcodec": "none", "acodec": "mp4a"},
            {"format_id": "p720", "ext": "mp4", "width": 1280, "height": 720, "vcodec": "avc1", "acodec": "none"},
            {"format_id": "p1080", "ext": "mp4", "width": 1920, "height": 1080, "vcodec": "avc1", "acodec": "none"}]}"#;
        let asked = "bv*[height<=480]+ba/b[height<=480]";
        let high_page = page(high);
        let now = |page: &serde_json::Value, s: &str| select(page, s).unwrap().ids();
        assert_eq!(taken(high, asked), None);
        let sel = relaxed(&upright_first(asked)).unwrap();
        assert_eq!(now(&high_page, &sel).as_deref(), Some("p720+s"), "{sel}");
        // A site that says no size: its one file.
        let plain = page(
            r#"{"title": "t", "formats": [{"format_id": "0", "ext": "mp4", "vcodec": "avc1", "acodec": "mp4a"}]}"#,
        );
        for s in [asked, "b[height<=1080]"] {
            assert_eq!(now(&plain, s), None);
            assert_eq!(now(&plain, &relaxed(s).unwrap()).as_deref(), Some("0"));
        }
    }
}
