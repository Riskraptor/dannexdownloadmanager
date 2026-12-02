//! A video DDM downloads itself, with no yt-dlp: a stream the browser's player loaded (an HLS or
//! DASH manifest), read by DDM (`mdm_tools::direct`), its pieces through DDM's engine, ffmpeg
//! only to join a picture and its sound. yt-dlp, when it is there, is asked only when the
//! stream's own addresses are dead and it played on a page.

use super::*;

impl App {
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
