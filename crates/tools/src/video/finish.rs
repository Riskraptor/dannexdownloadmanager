//! A run's file made by DDM itself once the engine's streams are in, where yt-dlp's run after them
//! would do no more than DDM does here: a picture and its sound joined into the MP4 as yt-dlp's
//! merger joins them (the same ffmpeg arguments), or a choice of one file that is the file
//! already. No helper process between the last byte and the finished file then; anything more
//! (subtitles, a conversion, a fixup yt-dlp makes) stays yt-dlp's run, as before.

use super::*;

/// What a run's arguments ask beside the download itself: subtitles, a conversion, a part of
/// the video (take.rs; never the engine's anyway). With any of them yt-dlp's run makes the file.
const MORE: [&str; 8] = [
    "-x",
    "--sub-langs",
    "--write-subs",
    "--write-auto-subs",
    "--embed-subs",
    "--convert-subs",
    "--download-sections",
    "--live-from-start",
];
/// Only of a choice that is one file already: yt-dlp's run puts it in another container.
const ANOTHER: &str = "--remux-video";

fn text<'a>(f: &'a Value, key: &str) -> Option<&'a str> {
    f.get(key).and_then(Value::as_str)
}

/// No stretched picture to fix (yt-dlp's `stretched_ratio`, FixupStretched).
fn unstretched(f: &Value) -> bool {
    f.get("stretched_ratio")
        .and_then(Value::as_f64)
        .is_none_or(|r| r == 1.0)
}

/// The quality as yt-dlp's `MDMQ` line says it: the formats and the picture's size.
fn quality(chosen: &Value) -> String {
    let id = text(chosen, "format_id").unwrap_or("?");
    let picture = chosen
        .get("requested_formats")
        .and_then(Value::as_array)
        .and_then(|fs| fs.iter().find(|f| text(f, "vcodec") != Some("none")))
        .unwrap_or(chosen);
    let resolution = match (
        picture.get("width").and_then(Value::as_u64),
        picture.get("height").and_then(Value::as_u64),
    ) {
        (Some(w), Some(h)) => format!("{w}x{h}"),
        (None, Some(h)) => format!("{h}p"),
        _ if text(picture, "vcodec") == Some("none") => "audio only".into(),
        _ => text(picture, "resolution").unwrap_or("unknown").to_owned(),
    };
    format!("{id} {resolution}")
}

/// What DDM can finish of the choice `chosen` (`plan`, its streams in place) with the run's
/// arguments `ours`: None leaves it to yt-dlp's run.
pub(super) enum Plain {
    /// The choice is one file, in place already.
    One(PathBuf),
    /// A picture and its sound to join into `plan.output`.
    Merge,
}

pub(super) fn plain(chosen: &Value, plan: &crate::streams::Plan, ours: &[String]) -> Option<Plain> {
    if ours.iter().any(|a| MORE.contains(&a.as_str())) || !unstretched(chosen) {
        return None;
    }
    match chosen.get("requested_formats").and_then(Value::as_array) {
        None => {
            let [s] = plan.streams.as_slice() else {
                return None;
            };
            // yt-dlp fixes a DASH M4A (FixupM4a) and HLS pieces (FixupM3u8) after them.
            let plain_file = matches!(text(chosen, "protocol"), Some("http" | "https"))
                && !(text(chosen, "ext") == Some("m4a")
                    && text(chosen, "container") == Some("m4a_dash"));
            (plain_file
                && !ours.iter().any(|a| a == ANOTHER)
                && s.path == plan.output
                && s.path.is_file())
            .then(|| Plain::One(s.path.clone()))
        }
        Some(fs) => {
            // yt-dlp's merger adds `aac_adtstoasc` for an HLS sound: its run does that one.
            let joinable = fs.len() == 2
                && plan.streams.len() == 2
                && fs.iter().all(|f| {
                    unstretched(f) && !text(f, "protocol").unwrap_or("").starts_with("m3u8")
                })
                && fs
                    .iter()
                    .filter(|f| text(f, "vcodec") != Some("none"))
                    .count()
                    == 1
                && plan.streams.iter().all(|s| s.path.is_file());
            joinable.then_some(Plain::Merge)
        }
    }
}

/// `dir/<stem>.temp.<ext>` for `dir/<stem>.<ext>`: where yt-dlp's merger writes first.
pub(super) fn temp_of(output: &Path) -> PathBuf {
    let stem = output.file_stem().unwrap_or_default().to_string_lossy();
    match output.extension() {
        Some(ext) => output.with_file_name(format!("{stem}.temp.{}", ext.to_string_lossy())),
        None => output.with_file_name(format!("{stem}.temp")),
    }
}

/// Join `chosen`'s picture and sound (in `plan`'s files) into `plan.output` as yt-dlp's merger
/// does: each stream copied as it is, the picture's first video track and the sound's first
/// audio track, the MP4's index at its start; the streams' files go once it is made. The page's
/// `chapters` go in with them.
fn merge(
    ffmpeg: &Path,
    chosen: &Value,
    plan: &crate::streams::Plan,
    chapters: Option<&Path>,
    stop: &AtomicBool,
) -> Result<(), Result<String, ()>> {
    let fs = chosen
        .get("requested_formats")
        .and_then(Value::as_array)
        .ok_or(Ok("no formats to join".to_owned()))?;
    let temp = temp_of(&plan.output);
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.stdin(std::process::Stdio::null());
    cmd.args(["-y", "-loglevel", "repeat+info"]);
    for s in &plan.streams {
        cmd.arg("-i").arg(&s.path);
    }
    if let Some(c) = chapters {
        cmd.args(["-f", "ffmetadata", "-i"]).arg(c);
    }
    cmd.args(["-c", "copy"]);
    for (i, f) in fs.iter().enumerate() {
        if text(f, "acodec") != Some("none") {
            cmd.args(["-map", &format!("{i}:a:0")]);
        }
        if text(f, "vcodec") != Some("none") {
            cmd.args(["-map", &format!("{i}:v:0")]);
        }
    }
    if chapters.is_some() {
        let n = plan.streams.len().to_string();
        cmd.args(["-map_metadata", "0", "-map_chapters", &n]);
    }
    cmd.args(["-movflags", "+faststart"]).arg(&temp);
    match crate::proc::output_until(cmd, "ffmpeg", Duration::from_secs(3600), Some(stop)) {
        Ok(_) => {}
        Err(ProcError::Stopped(_)) => {
            let _ = std::fs::remove_file(&temp);
            return Err(Err(()));
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            return Err(Ok(e.to_string()));
        }
    }
    std::fs::rename(&temp, &plan.output).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        Ok(format!("Cannot put the file in place: {e}"))
    })?;
    for s in &plan.streams {
        let _ = std::fs::remove_file(&s.path);
    }
    Ok(())
}

/// The run's file made by DDM ([`plain`]), what its page gives it (`extras`) as far as it goes in
/// along the way, the engine's streams in place: Some(the attempt's
/// end), or None when yt-dlp's run is to make it (it can't be made plainly, or DDM's join
/// failed: yt-dlp's run tries it again its own way and says why if it fails too).
pub(super) fn finished(
    chosen: &Value,
    plan: &crate::streams::Plan,
    ours: &[String],
    extras: &mut Extras,
    after: &After,
    progress: &Mutex<Progress>,
) -> Option<Attempt> {
    let t = Instant::now();
    match plain(chosen, plan, ours)? {
        // (Its index, if it has none, is given with every finished file's: supervise.rs.)
        Plain::One(f) => Some(Attempt::Done(f, Vec::new(), Some(quality(chosen)))),
        Plain::Merge => {
            let ffmpeg = after.ffmpeg.as_deref()?;
            let chapters = extras.chapters_file();
            let chapters = chapters.as_ref().map(|c| c.0.as_path());
            match merge(ffmpeg, chosen, plan, chapters, &after.stop) {
                Ok(()) => {
                    // In it already: no second pass for them.
                    if chapters.is_some() {
                        extras.chapters.clear();
                    }
                    tracing::info!(
                        "start time: video: picture and sound joined by DDM in {} ms",
                        t.elapsed().as_millis()
                    );
                    Some(Attempt::Done(
                        plan.output.clone(),
                        Vec::new(),
                        Some(quality(chosen)),
                    ))
                }
                Err(Err(())) => Some(Attempt::Stopped),
                Err(Ok(why)) => {
                    tracing::warn!("video: DDM's join failed ({why}); the helper joins them");
                    note(
                        progress,
                        "The picture and the sound couldn't be joined directly; joining them again"
                            .into(),
                    );
                    None
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan_of(dir: &Path, chosen: &Value) -> crate::streams::Plan {
        let plan = crate::streams::plan(chosen).unwrap();
        for s in &plan.streams {
            std::fs::write(&s.path, b"x").unwrap();
        }
        assert!(plan.output.starts_with(dir));
        plan
    }

    fn merged(dir: &Path) -> Value {
        serde_json::json!({
            "format_id": "137+251", "ext": "mp4",
            "filename": dir.join("Talk.mp4"),
            "requested_formats": [
                {"format_id": "137", "ext": "mp4", "vcodec": "avc1", "acodec": "none",
                 "protocol": "https", "url": "https://s.example/v", "width": 1920, "height": 1080},
                {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus",
                 "protocol": "https", "url": "https://s.example/a"}
            ]
        })
    }

    #[test]
    fn what_ddm_finishes_itself() {
        let dir = tempfile::tempdir().unwrap();
        let c = merged(dir.path());
        let plan = plan_of(dir.path(), &c);
        assert!(matches!(plain(&c, &plan, &[]), Some(Plain::Merge)));
        assert_eq!(quality(&c), "137+251 1920x1080");
        // Subtitles or a conversion: yt-dlp's run.
        for more in ["--sub-langs", "-x", "--embed-subs"] {
            assert!(plain(&c, &plan, &[more.to_owned()]).is_none(), "{more}");
        }
        // An MKV is joined as an MP4 is.
        let mkv = [ANOTHER.to_owned(), "mkv".to_owned()];
        assert!(matches!(plain(&c, &plan, &mkv), Some(Plain::Merge)));
        // An HLS sound: yt-dlp's merger fixes its ADTS frames.
        let mut hls = c.clone();
        hls["requested_formats"][1]["protocol"] = "m3u8_native".into();
        assert!(plain(&hls, &plan, &[]).is_none());
        // A stretched picture: yt-dlp's fixup.
        let mut wide = c.clone();
        wide["requested_formats"][0]["stretched_ratio"] = 1.33.into();
        assert!(plain(&wide, &plan, &[]).is_none());
    }

    #[test]
    fn one_file_is_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let one = serde_json::json!({
            "format_id": "18", "ext": "mp4", "vcodec": "avc1", "acodec": "mp4a.40.2",
            "protocol": "https", "url": "https://s.example/18", "width": 640, "height": 360,
            "filename": dir.path().join("Talk.mp4")
        });
        let plan = plan_of(dir.path(), &one);
        assert!(matches!(plain(&one, &plan, &[]), Some(Plain::One(f)) if f == plan.output));
        // To be an MKV: the helper's run puts it in one.
        assert!(plain(&one, &plan, &[ANOTHER.to_owned(), "mkv".to_owned()]).is_none());
        // YouTube's DASH M4A sound: yt-dlp rewrites its container.
        let m4a = serde_json::json!({
            "format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2",
            "container": "m4a_dash", "protocol": "https", "url": "https://s.example/140",
            "filename": dir.path().join("Talk.m4a")
        });
        let plan = plan_of(dir.path(), &m4a);
        assert!(plain(&m4a, &plan, &[]).is_none());
        assert_eq!(quality(&m4a), "140 audio only");
    }

    #[test]
    fn the_merge_goes_where_the_helpers_would() {
        assert_eq!(
            temp_of(Path::new("d/Talk.mp4")),
            Path::new("d").join("Talk.temp.mp4")
        );
    }
}
