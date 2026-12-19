//! Subtitles a site refuses never cost the video (#68), against a fake yt-dlp that answers as the
//! real one did for YouTube's automatic English captions: `Unable to download video subtitles for
//! 'en': HTTP Error 429: Too Many Requests`. Without `--ignore-errors` the fake fails the whole
//! run, as yt-dlp does; with it, it warns and saves the video.
//!
//! One program, four roles (no test harness, `harness = false`):
//! - run as `fake-ytdlp[.exe]` (a copy of itself): it is yt-dlp;
//! - run as `ffmpeg[.exe]` (another): it is ffmpeg, for a recording's file (recording.rs);
//! - run with `MDM_SUBS_RETRY_SECS` set (the retry's pause, shortened): it runs the checks;
//! - run plainly (`cargo test`): it runs itself again with that variable, the way to set it
//!   without touching its own environment.
//!
//! #769: with `page.json` beside it, the fake's page is that one (its formats' addresses on a lab
//! server, `{EXPIRES}` replaced by a time a little ahead each look-up); asked for its choice
//! (`-O "MDMJ %()j"`) it answers as yt-dlp does after choosing; and asked to download a choice
//! whose streams are already there (DDM's engine downloaded them), it merges them as yt-dlp
//! does ("has already been downloaded"), downloading only what isn't there.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use mdm_tools::video::{State, SubReason, Subs, VideoJob};

mod engine;
mod extras;
mod fake;
mod harness;
mod job;
mod list;
mod pieces;
mod recording;
mod start;
mod subtitles;
mod take;

use self::engine::*;
use self::extras::*;
use self::fake::*;
use self::harness::*;
use self::job::*;
use self::list::*;
use self::pieces::*;
use self::recording::*;
use self::start::*;
use self::subtitles::*;
use self::take::*;

fn main() -> ExitCode {
    let me = std::env::current_exe().expect("own path");
    let name = me.file_stem().map(|s| s.to_string_lossy().into_owned());
    if name.as_deref() == Some("fake-ytdlp") {
        return fake_ytdlp();
    }
    if name.as_deref() == Some("ffmpeg") {
        return fake_ffmpeg();
    }
    if listed("fake_ytdlp") {
        return ExitCode::SUCCESS;
    }
    if std::env::var_os("MDM_SUBS_RETRY_SECS").is_some() {
        checks(&me);
        translation_checks(&me);
        wanted_checks(&me);
        alone_checks(&me);
        job_checks(&me);
        begin_checks(&me);
        list_checks(&me);
        preloaded_checks(&me);
        engine_checks(&me);
        start_checks(&me);
        take_checks(&me);
        recording_checks(&me);
        extras_checks(&me);
        println!("fake_ytdlp: ok");
        return ExitCode::SUCCESS;
    }
    let status = Command::new(&me)
        .env("MDM_SUBS_RETRY_SECS", "1")
        // How long a recording waits for its broadcast to be back (30 minutes).
        .env("MDM_PIECES_PATIENCE_S", "8")
        .status()
        .expect("run the checks");
    if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
