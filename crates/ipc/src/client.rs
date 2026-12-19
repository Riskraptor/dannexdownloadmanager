//! Reaching the running app over its channel: commands (a second launch's, the browser's
//! helper's) and questions (the automation API), each on a connection of its own.

use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::{Command, Endpoint, Envelope, REPLY_WAIT, data_dir, endpoint_path, random_token};

/// How long a client reads for its answer ([`send`], [`request`]).
pub(crate) const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// How long a command whose answer doesn't come is sent again ([`Handover::send`]): long enough
/// for a computer held up by a full disk or a scan, short enough for a browser waiting to hear.
const SEND_WAIT: Duration = Duration::from_secs(8);
/// How long an app with too many connections open is tried again.
const BUSY_WAIT: Duration = Duration::from_secs(5);
/// The pause between two tries.
const PAUSE: Duration = Duration::from_millis(100);

/// What the app's channel says when it has too many connections open to read another: nothing was
/// taken.
pub(crate) const BUSY: &str = "busy";

/// Why a command didn't reach the app.
#[derive(Debug)]
pub enum SendError {
    /// No app listens (no channel file, or nothing at its port): starting one may help.
    NotRunning(String),
    /// An app answered but didn't take it (`too-large`, `gone` while it quits, …): starting
    /// another can't help.
    Refused(String),
    /// An app is there, but its answer didn't come: it may have the command or not. Sent again
    /// with its id ([`Handover`]), it is taken once.
    NoAnswer(String),
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SendError::NotRunning(e) => write!(f, "not running: {e}"),
            SendError::Refused(e) => write!(f, "refused: {e}"),
            SendError::NoAnswer(e) => write!(f, "no answer: {e}"),
        }
    }
}

/// A command for the running app, sent until it is known to have it. It carries an id of its own
/// ([`Command::handover`]), the same at every try, so the app takes it once however many tries
/// reach it: a link handed over while the computer is busy is neither lost nor downloaded twice.
pub struct Handover(Command);

impl Handover {
    /// `cmd`, with an id unless it has one. A question gets none: its answer is what it is sent
    /// for, so it is asked anew instead.
    pub fn new(mut cmd: Command) -> Handover {
        if cmd.handover.is_none() && !cmd.wants_reply() {
            cmd.handover = Some(random_token());
        }
        Handover(cmd)
    }

    /// The command with its id, for another way to the app (an open line).
    pub fn cmd(&self) -> &Command {
        &self.0
    }

    /// Send it: again for a while when the app's answer doesn't come, never when it said no.
    pub fn send(&self) -> Result<(), SendError> {
        again(
            SEND_WAIT,
            || self.once(),
            |e| matches!(e, SendError::NoAnswer(_)),
        )
    }

    /// Send it until the app has it or `wait` passes, whatever stands in the way: an app that
    /// holds the lock may have just been launched too, and open its channel within it. `there`
    /// is asked after each try that failed: false gives it up (`/exit`, whose app may be gone
    /// before its answer came).
    pub fn send_waiting(&self, wait: Duration, there: impl Fn() -> bool) -> Result<(), SendError> {
        again(wait, || self.once(), |_| there())
    }

    fn once(&self) -> Result<(), SendError> {
        acked(exchange(&self.0, ANSWER_WAIT)?)
    }
}

/// `attempt` until it succeeds, `wait` has passed, or `more` says its error is final.
fn again<T>(
    wait: Duration,
    mut attempt: impl FnMut() -> Result<T, SendError>,
    more: impl Fn(&SendError) -> bool,
) -> Result<T, SendError> {
    let start = Instant::now();
    loop {
        match attempt() {
            Err(e) if start.elapsed() < wait && more(&e) => std::thread::sleep(PAUSE),
            got => return got,
        }
    }
}

/// Send `cmd` to a running Dannex Download Manager ([`Handover::send`]).
pub fn send(cmd: &Command) -> Result<(), SendError> {
    Handover::new(cmd.clone()).send()
}

/// Ask the running app something (automation API) and return its one-line answer.
pub fn request(cmd: &Command) -> Result<String, String> {
    exchange(cmd, ANSWER_WAIT).map_err(|e| e.to_string())
}

/// Ask the running app something and return its one-line answer, whatever it is (an older app
/// answers `ok` to a question it doesn't know); or why it didn't reach an app: none listens
/// (`NotRunning`), or it took the line but gave no answer (`NoAnswer`). Never starts one.
///
/// It waits a second longer than the app's channel gives the app (2 s), so an app
/// too busy to answer in time is heard saying `timeout` rather than taken for a closed line.
pub fn request_checked(cmd: &Command) -> Result<String, SendError> {
    exchange(cmd, REPLY_WAIT + Duration::from_secs(1))
}

/// A command's answer line: `ok`, or why the app didn't take it.
pub(crate) fn acked(ack: String) -> Result<(), SendError> {
    match ack.trim() {
        "ok" => Ok(()),
        "" | BUSY => Err(SendError::NoAnswer(ack)),
        _ => Err(SendError::Refused(ack)),
    }
}

/// Whether a copy of DDM may be running: false only when the data folder's instance lock
/// ([`super::instance_lock`], which every running copy holds) can be taken (and it is let go at
/// once); without a lock file it can't tell, and the connection says. Asked before
/// connecting: Windows takes two seconds to refuse a port nobody listens on (the connection's
/// 500 ms limit cut it short), which every start while DDM wasn't running paid, the browser's
/// hand-over and the command line too, for the ipc.json a closed DDM leaves behind.
pub fn instance_running() -> bool {
    data_dir().is_some_and(|dir| lock_held(&dir).unwrap_or(true))
}

/// Whether a copy of DDM is known to be running: its lock is there and held.
pub fn instance_held() -> bool {
    data_dir().is_some_and(|dir| lock_held(&dir) == Some(true))
}

/// Whether the instance lock in `dir` is held; None: there is no lock file to tell by.
pub(crate) fn lock_held(dir: &Path) -> Option<bool> {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(dir.join("instance.lock"))
        .ok()?;
    let free = file.try_lock().is_ok();
    if free {
        let _ = file.unlock();
    }
    Some(!free)
}

/// One request line out, one answer line back (read for up to `wait`). An app with too many
/// connections open took nothing: tried again.
fn exchange(cmd: &Command, wait: Duration) -> Result<String, SendError> {
    let start = Instant::now();
    loop {
        let (s, _) = request_line(cmd, wait)?;
        let mut answer = String::new();
        BufReader::new(s)
            .read_line(&mut answer)
            .map_err(|e| SendError::NoAnswer(e.to_string()))?;
        let answer = answer.trim_end();
        if answer != BUSY || start.elapsed() >= BUSY_WAIT {
            return Ok(answer.to_owned());
        }
        std::thread::sleep(PAUSE);
    }
}

/// A connection to the running app with `cmd`'s request line sent (its answer read for up to
/// `wait`), and the channel file it was read from.
pub(crate) fn request_line(
    cmd: &Command,
    wait: Duration,
) -> Result<(TcpStream, Vec<u8>), SendError> {
    let not_running = |e: String| SendError::NotRunning(e);
    if !instance_running() {
        return Err(not_running("no copy holds the instance lock".into()));
    }
    let path = endpoint_path().ok_or_else(|| not_running("no data dir".into()))?;
    let file = std::fs::read(&path).map_err(|e| not_running(e.to_string()))?;
    let ep: Endpoint = serde_json::from_slice(&file).map_err(|e| not_running(e.to_string()))?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, ep.port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(500))
        .map_err(|e| not_running(e.to_string()))?;
    s.set_read_timeout(Some(wait)).ok();
    let line = serde_json::to_string(&Envelope {
        token: ep.token,
        cmd: cmd.clone(),
    })
    .map_err(|e| SendError::Refused(e.to_string()))?;
    // Closed before it was all read: it may have said why, or be gone.
    s.write_all(format!("{line}\n").as_bytes())
        .map_err(|e| SendError::NoAnswer(e.to_string()))?;
    Ok((s, file))
}

/// The hand-overs the app was given lately ([`Command::handover`]), the oldest forgotten first.
#[derive(Default)]
pub(crate) struct Given(Mutex<(VecDeque<String>, HashSet<String>)>);

/// Hand-overs remembered: far more than are sent again within a sender's wait.
const REMEMBERED: usize = 4096;

impl Given {
    /// `give` the app the hand-over `id`, unless it has it already (then true, as it was given).
    /// Two tries at once wait for each other.
    pub(crate) fn once(&self, id: Option<&str>, give: impl FnOnce() -> bool) -> bool {
        // An older sender's command has none, and nothing sends such a long one.
        let Some(id) = id.filter(|id| (1..=64).contains(&id.len())) else {
            return give();
        };
        let mut lately = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (order, ids) = &mut *lately;
        if ids.contains(id) {
            return true;
        }
        let given = give();
        if given {
            ids.insert(id.to_owned());
            order.push_back(id.to_owned());
            while order.len() > REMEMBERED
                && let Some(old) = order.pop_front()
            {
                ids.remove(&old);
            }
        }
        given
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lost answer is tried again, a no is final, and the wait ends it.
    #[test]
    fn only_a_lost_answer_is_sent_again() {
        let tries = std::cell::Cell::new(0);
        let lost = |e: &SendError| matches!(e, SendError::NoAnswer(_));
        let got = again(
            Duration::from_secs(5),
            || {
                tries.set(tries.get() + 1);
                if tries.get() < 3 {
                    acked(String::new())
                } else {
                    acked("ok".into())
                }
            },
            lost,
        );
        assert!(got.is_ok());
        assert_eq!(tries.replace(0), 3);
        let no = again(
            Duration::from_secs(5),
            || {
                tries.set(tries.get() + 1);
                acked("gone".into())
            },
            lost,
        );
        assert!(matches!(no, Err(SendError::Refused(e)) if e == "gone"));
        assert_eq!(tries.get(), 1);
        let over = again(Duration::ZERO, || acked(BUSY.into()), lost);
        assert!(matches!(over, Err(SendError::NoAnswer(_))));
    }

    /// Commands carry an id, the same at every try; questions none.
    #[test]
    fn a_command_keeps_its_id() {
        let url = |u: &str| Command {
            url: Some(u.into()),
            ..Default::default()
        };
        let (a, b) = (
            Handover::new(url("http://x/a")),
            Handover::new(url("http://x/a")),
        );
        assert!(a.cmd().handover.is_some());
        assert_ne!(a.cmd().handover, b.cmd().handover);
        let same = Handover::new(a.cmd().clone());
        assert_eq!(same.cmd().handover, a.cmd().handover);
        let question = Command {
            query: Some("list".into()),
            ..Default::default()
        };
        assert_eq!(Handover::new(question).cmd().handover, None);
    }

    /// The oldest are forgotten, one the app didn't get is given again.
    #[test]
    fn a_hand_over_is_given_once() {
        let given = Given::default();
        let count = std::cell::Cell::new(0);
        let give = || {
            count.set(count.get() + 1);
            true
        };
        assert!(!given.once(Some("a"), || false), "the app is quitting");
        assert!(given.once(Some("a"), give) && given.once(Some("a"), give));
        assert_eq!(count.get(), 1);
        assert!(given.once(None, give) && given.once(None, give));
        assert_eq!(count.get(), 3, "an older sender's: as it comes");
        for n in 0..REMEMBERED {
            given.once(Some(&format!("n{n}")), || true);
        }
        assert!(given.once(Some("a"), give));
        assert_eq!(count.get(), 4);
    }
}
