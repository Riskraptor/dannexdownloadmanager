//! A helper started supervised: in a job or a process group of its own (#61), in a folder of DDM's
//! (`place`), without a window, its stderr's tail kept
//! for the message, run to its end within a time or until it is no longer needed.

use super::*;

/// Lines of stderr kept for error messages.
const TAIL: usize = 20;
/// How many `WARNING:` lines a run keeps (`Spawned::warnings`).
const WARNINGS_KEPT: usize = 50;

/// A job of its own for one helper and every process it starts (#61): on Windows `yt-dlp.exe`
/// is a launcher whose child does the work, and ffmpeg runs under that child. Closing the job
/// (`Spawned::kill`, or DDM ending in any way) ends them all; ending the launcher alone left the
/// download running, holding its file and the bandwidth.
#[cfg(windows)]
fn new_job() -> Option<win32job::Job> {
    let mut info = win32job::ExtendedLimitInfo::new();
    info.limit_kill_on_job_close();
    win32job::Job::create_with_limit_info(&info).ok()
}

/// A running helper with its stderr tail.
pub struct Spawned {
    /// Waited for through [`Spawned::try_wait`] and [`Spawned::end`] alone: once the system has
    /// said how it ended, its number, which is its group's too, may be given to another.
    child: Child,
    /// The system has said how it ended: its number isn't ours any more.
    #[cfg(unix)]
    forgotten: bool,
    tail: Arc<Mutex<VecDeque<String>>>,
    /// Every `WARNING:` line (a few dozen at most): a subtitle yt-dlp couldn't get is said early,
    /// and the tail has moved past it by the end (#68).
    warnings: Arc<Mutex<Vec<String>>>,
    /// The stderr reader has read to the end (the helper and all that hold it closed it).
    stderr_done: Arc<std::sync::atomic::AtomicBool>,
    name: String,
    #[cfg(windows)]
    job: Option<win32job::Job>,
}

impl Spawned {
    /// Its standard output, for the one who reads it (once).
    pub fn stdout(&mut self) -> std::process::ChildStdout {
        self.child.stdout.take().expect("piped, and taken once")
    }

    /// How the helper itself ended, if it has. What it started may run on, until
    /// [`Spawned::kill`].
    pub fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        // Looked at only: until it is forgotten its number stays its group's, with which what it
        // left running is ended.
        #[cfg(unix)]
        if !self.forgotten {
            return group::ended(self.child.id());
        }
        self.child.try_wait()
    }

    /// End the helper and everything it started: its job, or its process group. A helper dropped
    /// ends the same way.
    pub fn kill(&mut self) {
        #[cfg(unix)]
        if !self.forgotten {
            group::end(self.child.id());
        }
        let _ = self.child.kill();
        #[cfg(windows)]
        drop(self.job.take());
    }

    /// [`Spawned::kill`], and wait until it is gone.
    pub fn end(&mut self) {
        self.kill();
        #[cfg(unix)]
        self.forget();
        let _ = self.child.wait();
    }

    /// Its number is about to be given back.
    #[cfg(unix)]
    fn forget(&mut self) {
        if !std::mem::replace(&mut self.forgotten, true) {
            group::over(self.child.id());
        }
    }

    /// The last stderr lines, for an error message.
    pub fn tail(&self) -> String {
        self.tail
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// [`Spawned::tail`] once it has ended: its last lines are waited for (the stderr reader is
    /// another thread, and on a busy machine it came after the exit was seen: "stopped without
    /// saying why"), up to two seconds, as something it started may keep stderr open.
    pub fn last_words(&self) -> String {
        let end = Instant::now() + Duration::from_secs(2);
        while !self.stderr_done.load(std::sync::atomic::Ordering::Acquire) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        self.tail()
    }

    /// The tool's `WARNING:` lines so far, oldest first, without the word.
    pub fn warnings(&self) -> Vec<String> {
        self.warnings.lock().unwrap().clone()
    }

    /// A failure with what the tool said (its last `ERROR:` line, else its last line). Called
    /// once it has ended ([`Spawned::last_words`]).
    pub fn failure(&self) -> ProcError {
        self.last_words();
        let tail = self.tail.lock().unwrap();
        let message = tail
            .iter()
            .rev()
            .find(|l| l.starts_with("ERROR:"))
            .or(tail.back())
            .map(|l| l.trim_start_matches("ERROR:").trim().to_owned())
            .unwrap_or_else(|| "it stopped without saying why".into());
        let warnings = self.warnings.lock().unwrap();
        ProcError::Failed {
            tool: self.name.clone(),
            message: with_cookie_trouble(with_reason(message, &tail), &warnings, &tail),
        }
    }
}

#[cfg(unix)]
impl Drop for Spawned {
    fn drop(&mut self) {
        self.kill();
        self.forget();
        // Its first process, so that none is left behind as a name without a program.
        let _ = self.child.try_wait();
    }
}

/// A failure's `message` with why, when yt-dlp says no more than that the ffmpeg it had download
/// a stream ended with a number: what that said itself before it (never an address, which may
/// carry a key), the server's answer first.
pub(super) fn with_reason(message: String, tail: &VecDeque<String>) -> String {
    if !message.contains("ffmpeg exited with code") {
        return message;
    }
    // `[http @ 000001] HTTP error 503 Service Unavailable`
    let said = || {
        tail.iter().rev().filter_map(|l| {
            let (by, what) = l.strip_prefix('[')?.split_once("] ")?;
            (by.contains(" @ ") && !what.contains("://")).then_some(what.trim())
        })
    };
    let answer = said().find(|w| w.to_ascii_lowercase().contains("http error"));
    match answer.or_else(|| said().next()) {
        Some(why) => format!("{message} ({why})"),
        None => message,
    }
}

/// A failure's `message` with what yt-dlp said earlier about the browser's cookies, when that
/// isn't the message itself (#229): Chrome's cookies it couldn't decrypt are only a warning,
/// and the site's "sign in" that follows is the error; "failed to load cookies" comes after the
/// line saying why.
pub(super) fn with_cookie_trouble(
    message: String,
    warnings: &[String],
    tail: &VecDeque<String>,
) -> String {
    let earlier = warnings
        .iter()
        .map(String::as_str)
        .chain(tail.iter().map(|l| {
            l.trim_start_matches("ERROR:")
                .trim_start_matches("WARNING:")
                .trim()
        }))
        .find(|l| cookie_trouble(l) && *l != message && !message.contains(*l));
    match earlier {
        Some(why) => format!("{message} ({why})"),
        None => message,
    }
}

/// Start `cmd` supervised: no window, in the job or group, stdout piped for the caller, stderr kept
/// as a tail, with a PATH it can walk ([`with_usable_path`], #508), in the helpers' folder.
pub fn spawn(cmd: Command, name: &str) -> Result<Spawned, ProcError> {
    spawn_with(cmd, name, None)
}

/// [`spawn`], `input` written to the helper's standard input and closed (yt-dlp's options read
/// from it: `proc::youtube`); none: nothing to read (a question ends it instead of waiting).
pub fn spawn_with(
    mut cmd: Command,
    name: &str,
    input: Option<String>,
) -> Result<Spawned, ProcError> {
    with_usable_path(&mut cmd);
    place::in_its_folder(&mut cmd);
    #[cfg(unix)]
    group::lead(&mut cmd);
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| ProcError::Start(name.to_owned(), e))?;
    #[cfg(unix)]
    group::started(child.id());
    #[cfg(windows)]
    let job = new_job().filter(|job| {
        use std::os::windows::io::AsRawHandle;
        job.assign_process(child.as_raw_handle() as isize).is_ok()
    });
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        std::thread::spawn(move || {
            use std::io::Write;
            // Closed once written: the helper reads to its end.
            let _ = stdin.write_all(text.as_bytes());
        });
    }
    let tail = Arc::new(Mutex::new(VecDeque::new()));
    let warnings = Arc::new(Mutex::new(Vec::new()));
    let stderr_done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    if let Some(err) = child.stderr.take() {
        let (tail, warnings, done) = (tail.clone(), warnings.clone(), stderr_done.clone());
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                if let Some(w) = line.strip_prefix("WARNING:") {
                    let mut ws = warnings.lock().unwrap();
                    if ws.len() < WARNINGS_KEPT {
                        ws.push(w.trim().to_owned());
                    }
                }
                let mut t = tail.lock().unwrap();
                if t.len() >= TAIL {
                    t.pop_front();
                }
                t.push_back(line);
            }
            done.store(true, std::sync::atomic::Ordering::Release);
        });
    } else {
        stderr_done.store(true, std::sync::atomic::Ordering::Release);
    }
    Ok(Spawned {
        child,
        #[cfg(unix)]
        forgotten: false,
        tail,
        warnings,
        stderr_done,
        name: name.to_owned(),
        #[cfg(windows)]
        job,
    })
}

/// Run `cmd` to the end within `timeout` and return its stdout (killed on timeout).
pub fn output(cmd: Command, name: &str, timeout: Duration) -> Result<Vec<u8>, ProcError> {
    output_until(cmd, name, timeout, None)
}

/// [`output`], killed too as soon as `stop` is set ([`ProcError::Stopped`]).
pub fn output_until(
    cmd: Command,
    name: &str,
    timeout: Duration,
    stop: Option<&AtomicBool>,
) -> Result<Vec<u8>, ProcError> {
    output_with(cmd, name, timeout, stop, None)
}

/// [`output_until`], `input` written to the helper's standard input ([`spawn_with`]).
pub fn output_with(
    cmd: Command,
    name: &str,
    timeout: Duration,
    stop: Option<&AtomicBool>,
    input: Option<String>,
) -> Result<Vec<u8>, ProcError> {
    match output_kept(cmd, name, timeout, stop, input) {
        (stdout, None) => Ok(stdout),
        (_, Some(e)) => Err(e),
    }
}

/// [`output_with`], with what it printed before it failed too.
pub fn output_kept(
    cmd: Command,
    name: &str,
    timeout: Duration,
    stop: Option<&AtomicBool>,
    input: Option<String>,
) -> (Vec<u8>, Option<ProcError>) {
    use std::sync::atomic::Ordering::SeqCst;
    let none = |e: ProcError| (Vec::new(), Some(e));
    let stopped = || stop.is_some_and(|s| s.load(SeqCst));
    if stopped() {
        return none(ProcError::Stopped(name.to_owned()));
    }
    let mut s = match spawn_with(cmd, name, input) {
        Ok(s) => s,
        Err(e) => return none(e),
    };
    let out = s.stdout();
    let ended = Arc::new(AtomicBool::new(false));
    let reader = {
        let ended = ended.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = reading(out, || ended.load(SeqCst)).read_to_end(&mut buf);
            buf
        })
    };
    let deadline = Instant::now() + timeout;
    let given_up = loop {
        match s.try_wait() {
            Ok(Some(status)) => {
                ended.store(true, SeqCst);
                let stdout = reader.join().unwrap_or_default();
                // (`failure` waits for the stderr reader's last lines.)
                return (stdout, (!status.success()).then(|| s.failure()));
            }
            Ok(None) if Instant::now() >= deadline => break ProcError::Timeout(name.to_owned()),
            Ok(None) if stopped() => break ProcError::Stopped(name.to_owned()),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => break ProcError::Start(name.to_owned(), e),
        }
    };
    s.end();
    ended.store(true, SeqCst);
    none(given_up)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stream's download that failed says why, in the program's own last words, with no address.
    #[test]
    fn a_streams_failure_has_its_reason() {
        let of = |lines: &[&str]| {
            let tail: VecDeque<String> = lines.iter().map(|l| (*l).to_owned()).collect();
            with_reason("ffmpeg exited with code 8".into(), &tail)
        };
        assert_eq!(
            of(&[
                "[http @ 0000000000793580] HTTP error 503 Service Unavailable",
                "[in#0 @ 0000000000796d80] Error opening input: Server returned 5XX Server Error reply",
                "Error opening input file http://live.example/a.m3u8?key=1.",
                "ERROR: ffmpeg exited with code 8",
            ]),
            "ffmpeg exited with code 8 (HTTP error 503 Service Unavailable)"
        );
        assert_eq!(
            of(&[
                "[in#0 @ 01] Error opening input: Error number -138 occurred",
                "[hls @ 02] keepalive request failed for 'http://live.example/a?key=1'",
            ]),
            "ffmpeg exited with code 8 (Error opening input: Error number -138 occurred)"
        );
        assert_eq!(of(&["ERROR: x"]), "ffmpeg exited with code 8");
        assert_eq!(with_reason("private".into(), &VecDeque::new()), "private");
    }
}
