//! A video DDM downloads itself, with no yt-dlp: a stream the browser's player loaded (an HLS or
//! DASH manifest), read by DDM (`mdm_tools::direct`), its pieces through DDM's engine, ffmpeg
//! only to join a picture and its sound. yt-dlp, when it is there, is asked only when the
//! stream's own addresses are dead and it played on a page.

use super::*;

/// Did file download `item`'s last run end on its address answering with a video stream's
/// playlist (`mdm_engine::Error::GotStream`)?
pub(super) fn got_stream(item: &Item) -> bool {
    item.video.is_none()
        && matches!(
            item.snap.as_ref().and_then(|s| s.failure.as_ref()),
            Some(mdm_engine::Error::GotStream)
        )
}

/// The name a file download whose address is a video stream's playlist goes by as a video: the
/// page's title the browser gave (`video_title`), as a video's is made of it, else its own stem;
/// its type is the stream's, found as it finishes (`.mp4` until then).
pub(super) fn stream_name(item: &Item) -> String {
    let page = item
        .context
        .referer
        .as_deref()
        .or(item.context.url.as_deref());
    let stem = item
        .context
        .video_title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| mdm_engine::naming::nice_title(t, page))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            item.dest
                .file_stem()
                .map_or_else(|| "video".to_owned(), |s| s.to_string_lossy().into_owned())
        });
    format!("{stem}.mp4")
}

impl App {
    /// File download `id` ended on its address answering with a video stream's playlist (an
    /// HLS playlist, a DASH manifest at an address with no `.m3u8` or `.mpd`, served as a file):
    /// it goes on at once as a video DDM reads itself (`start_direct_video`), its best quality,
    /// named after its page's title, with the browser's Referer, Origin, User-Agent and cookies
    /// as its file had. False for any other end.
    pub(super) fn as_stream(&mut self, id: u64) -> bool {
        let shown = self.progress.iter().any(|p| p.id == id && !p.hidden);
        let Some(item) = self.item(id) else {
            return false;
        };
        if !got_stream(item) {
            return false;
        }
        tracing::info!("download {id}: its address is a video stream's playlist; read as a video");
        let name = stream_name(item);
        item.dest = item.dest.with_file_name(&name);
        item.file_name = name;
        let from = [item.context.referer.as_deref(), Some(item.url.as_str())];
        item.category = Category::of_download(&item.file_name, &from);
        item.size = None;
        item.downloaded = 0;
        item.live = None;
        item.video = Some(model::VideoSpec {
            selector: mdm_tools::direct::BEST.to_owned(),
            direct: Some(item.url.to_string()),
            ..Default::default()
        });
        // i18n: event log entry: the download's address answered with a video stream's playlist instead of a file, so DDM downloads it as a video by itself
        item.note(crate::i18n::t(
            "The address is a video stream: downloading it as a video",
        ));
        self.dirty = true;
        self.start_video(id, shown);
        true
    }

    /// Start video `id`, a stream DDM reads itself (`VideoSpec::direct`). Refresh download
    /// address may have given it another stream (read from there) or the page it plays on (the
    /// stream as first read, the page asked when its addresses die); either way its pieces on
    /// the disk are kept and gone on with.
    pub(super) fn start_direct_video(
        &mut self,
        id: u64,
        show: bool,
        spec: model::VideoSpec,
        engine: mdm_tools::streams::Engine,
        ffmpeg: Option<mdm_tools::Installed>,
        ytdlp: Option<mdm_tools::Installed>,
    ) {
        let Some(look) = self.start_look(id) else {
            return;
        };
        let Some(item) = self.item(id) else { return };
        let browser = crate::videodlg::from_browser(&item.context);
        let first = spec.direct.clone().unwrap_or_default();
        let refreshed = item.url.as_str() != first;
        let (manifest, page) =
            if !refreshed || crate::videolookup::stream_address(item.url.as_str()) {
                (item.url.clone(), item.context.referer.clone())
            } else {
                (
                    url::Url::parse(&first).unwrap_or_else(|_| item.url.clone()),
                    Some(item.url.to_string()),
                )
            };
        // The quality menu's reading, for the first run only, while fresh.
        let read = item
            .direct_read
            .take()
            .filter(|(_, at)| at.elapsed() < crate::videolookup::TTL && !refreshed)
            .map(|(r, _)| (*r).clone());
        let start = mdm_tools::video::DirectStart {
            manifest,
            read,
            selector: spec.selector.clone(),
            asked: mdm_tools::direct::Asked::of(&browser),
            saved: spec.saved.clone(),
            ffmpeg: ffmpeg.map(|f| f.exe),
            page: ytdlp.zip(page).map(|(t, p)| (t.exe, p, browser)),
            engine,
            expected: item.size,
            subs: spec.subs.clone(),
        };
        let job = mdm_tools::video::VideoJob::begin_direct(start, move || look.video());
        tracing::info!("video {}: started, read by DDM itself (no yt-dlp)", item.id);
        // i18n: event log entry: a video download started that DDM downloads itself, reading the stream the browser's player loaded, with no helper program
        item.note(crate::i18n::t("Started: the stream is read by DDM itself"));
        let url = item.url.clone();
        item.live = Some(Live::new(model::Job::Video { job, url }, item.downloaded));
        item.status = Status::Downloading;
        item.error = None;
        item.last_try = Some(model::now_stamp());
        self.dirty = true;
        if show {
            self.open_started_progress(id);
        }
    }
}
