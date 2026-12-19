//! A file's type when its address is a program on the server (`play.php?id=7`): yt-dlp takes the
//! address's word for it, `php`, which no player opens and which it then refuses to save. The
//! type is the file's: what the server said it sends where yt-dlp asked, else the usual one, and
//! the saved file is named for what it holds (`video::named_for_content`).

use serde_json::Value;

/// yt-dlp's word for a file whose type it can't tell.
const UNKNOWN: &str = "unknown_video";

/// The types a video site sends whole, as an extension.
const MEDIA: [&str; 16] = [
    "mp4", "m4v", "webm", "mkv", "mov", "flv", "avi", "ts", "3gp", "ogv", "m4a", "mp3", "aac",
    "ogg", "opus", "wav",
];

/// Whether `ext` is a server's program or page, not a file's type.
fn program(ext: &str) -> bool {
    // As a download's name is judged: `get.php` sent as a video is `get.mp4`.
    ext.eq_ignore_ascii_case(UNKNOWN)
        || mdm_engine::naming::typed(&format!("a.{ext}"), Some("video/mp4")) == "a.mp4"
            && !ext.eq_ignore_ascii_case("mp4")
}

/// The type of format `id`, whose address says `ext`; `video`: it has a picture. yt-dlp names a
/// plain file's format after the type the server answered with (`fmp4`).
pub(super) fn media_ext(ext: String, id: &str, video: bool) -> String {
    if ext.is_empty() || !program(&ext) {
        return ext;
    }
    let said = id.strip_prefix('f').unwrap_or_default();
    match MEDIA.iter().find(|m| **m == said) {
        Some(m) => (*m).to_owned(),
        None if video => "mp4".into(),
        None => "m4a".into(),
    }
}

/// `page`, a looked-up one, with the type of each of its formats put right; what each is called
/// and where it is stay as they are. A page that is a file itself lists no formats, rather than
/// an empty list (yt-dlp writes one, and then finds nothing in it).
pub(crate) fn mend(page: &mut Value) {
    let empty = page["formats"].as_array().is_some_and(Vec::is_empty);
    if empty && page["url"].is_string() {
        page.as_object_mut().map(|p| p.remove("formats"));
    }
    one(page);
    for list in ["formats", "requested_formats"] {
        let formats = page.get_mut(list).and_then(Value::as_array_mut);
        for f in formats.into_iter().flatten() {
            one(f);
        }
    }
}

fn one(format: &mut Value) {
    let Some(ext) = format["ext"].as_str().map(str::to_owned) else {
        return;
    };
    let video = format["vcodec"].as_str() != Some("none");
    let id = format["format_id"].as_str().unwrap_or_default().to_owned();
    let right = media_ext(ext.clone(), &id, video);
    if right == ext {
        return;
    }
    for field in ["ext", "video_ext", "audio_ext"] {
        if format[field].as_str() == Some(ext.as_str()) {
            format[field] = right.clone().into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_programs_address_is_no_type() {
        let t = |ext: &str, id: &str, video| media_ext(ext.into(), id, video);
        assert_eq!(t("php", "0", true), "mp4");
        assert_eq!(t("aspx", "0", false), "m4a");
        assert_eq!(t("unknown_video", "0", true), "mp4");
        assert_eq!(t("php", "fwebm", true), "webm", "as the server said");
        assert_eq!(t("php", "fexe", true), "mp4", "no other type is taken");
        for kept in ["mp4", "webm", "m4a", "mhtml", "exe", ""] {
            assert_eq!(t(kept, "0", true), kept);
        }

        let mut page = serde_json::json!({
            "title": "Clip", "ext": "php", "format_id": "fmp4", "url": "https://a.test/play.php?id=1",
            "formats": [{"format_id": "fmp4", "ext": "php", "video_ext": "php", "audio_ext": "none",
                "url": "https://a.test/play.php?id=1"}]
        });
        mend(&mut page);
        assert_eq!(page["ext"], "mp4");
        let f = &page["formats"][0];
        assert_eq!(
            (&f["ext"], &f["video_ext"], &f["audio_ext"]),
            (&"mp4".into(), &"mp4".into(), &"none".into())
        );
        assert_eq!(f["url"], "https://a.test/play.php?id=1");
        assert!(page.get("requested_formats").is_none());

        let mut file = serde_json::json!({"ext": "unknown_video", "format_id": "0",
            "url": "https://a.test/play.php?id=2", "formats": []});
        mend(&mut file);
        assert!(file.get("formats").is_none() && file["ext"] == "mp4");
        let mut nothing = serde_json::json!({"ext": "mp4", "formats": []});
        mend(&mut nothing);
        assert!(nothing.get("formats").is_some());
    }
}
