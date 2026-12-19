//! One ffmpeg run: its progress read from `-progress`, stopped when asked or stuck, a full
//! disk told apart from other failures.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::media::Media;
use super::plan::Plan;
use super::{ConvertError, Job, command, is_no_space};

/// One ffmpeg run of `plan` into `temp`.
pub(super) fn run(
    job: &Job,
    media: &Media,
    plan: &Plan,
    temp: &Path,
    progress: &dyn Fn(f32),
    stop: &AtomicBool,
) -> Result<(), ConvertError> {
    let mut cmd = command(&job.ffmpeg);
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y"]);
    cmd.args(&plan.before);
    cmd.arg("-i").arg(&job.input);
    cmd.args(&plan.args);
    cmd.args(["-progress", "pipe:1", "-nostats", "-f", job.target.format()]);
    cmd.arg(temp);
    let mut child =
        crate::proc::spawn(cmd, "ffmpeg").map_err(|e| ConvertError::Failed(e.to_string()))?;
    let out = child.child.stdout.take().expect("piped");
    let duration = media.duration.filter(|d| *d > 0.0);
    let done = Arc::new(Mutex::new(0.0f32));
    let seen = done.clone();
    let ended = Arc::new(AtomicBool::new(false));
    let over = ended.clone();
    let reader = std::thread::spawn(move || {
        let out = crate::proc::reading(out, || over.load(Ordering::SeqCst));
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let micros = line
                .strip_prefix("out_time_us=")
                .or_else(|| line.strip_prefix("out_time_ms="))
                .and_then(|v| v.trim().parse::<i64>().ok());
            if let (Some(us), Some(d)) = (micros, duration) {
                let f = (us.max(0) as f64 / 1e6 / d).clamp(0.0, 1.0) as f32;
                *seen.lock().unwrap() = f;
            }
            if line == "progress=end" {
                *seen.lock().unwrap() = 1.0;
            }
        }
    });
    let mut shown = -1.0f32;
    let mut last_change = Instant::now();
    loop {
        if stop.load(Ordering::Relaxed) {
            child.kill();
            let _ = child.child.wait();
            ended.store(true, Ordering::SeqCst);
            let _ = reader.join();
            return Err(ConvertError::Stopped);
        }
        match child.child.try_wait() {
            Ok(Some(status)) => {
                ended.store(true, Ordering::SeqCst);
                let _ = reader.join();
                if status.success() {
                    progress(1.0);
                    return Ok(());
                }
                let message = match child.failure() {
                    crate::proc::ProcError::Failed { message, .. } => message,
                    other => other.to_string(),
                };
                let tail = child.tail();
                if is_no_space(&tail) || is_no_space(&message) {
                    return Err(ConvertError::NoSpace);
                }
                return Err(ConvertError::Failed(message));
            }
            Ok(None) => {}
            Err(e) => return Err(ConvertError::Failed(e.to_string())),
        }
        let now = *done.lock().unwrap();
        if (now - shown).abs() >= 0.002 {
            shown = now;
            last_change = Instant::now();
            progress(now);
        } else if last_change.elapsed() > Duration::from_secs(600) {
            // Ten minutes without a frame: stuck (a broken file, a card that hung).
            child.kill();
            let _ = child.child.wait();
            ended.store(true, Ordering::SeqCst);
            let _ = reader.join();
            return Err(ConvertError::Failed(
                "the conversion stopped making progress".into(),
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
