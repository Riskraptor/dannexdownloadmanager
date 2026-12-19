//! Running a program for the update: no input, its error output kept, ended once past its
//! bound or when Cancel says so.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How a program the update ran ended.
#[derive(Debug, PartialEq)]
pub enum Ran {
    /// It ended by itself: its exit code (none when a signal ended it) and what it wrote to its
    /// error output.
    Exited(Option<i32>, String),
    /// It ran past its bound and was ended.
    TimedOut,
    /// Cancel ended it.
    Stopped,
    /// It couldn't start.
    Failed(String),
}

/// Run `cmd` (no input; its error output kept), ended once it runs past `limit` or when `stop`
/// says so.
pub fn run_bounded(cmd: &mut Command, limit: Duration, stop: &dyn Fn() -> bool) -> Ran {
    use std::io::Read;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Ran::Failed(e.to_string()),
    };
    // Read on a thread of its own: a full pipe never holds the program.
    let (tx, rx) = std::sync::mpsc::channel();
    if let Some(mut err) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = err.read_to_string(&mut text);
            let _ = tx.send(text);
        });
    }
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                // A program it left running may keep the pipe open: not waited for long.
                let text = rx.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
                return Ran::Exited(status.code(), text);
            }
            Ok(None) => {}
            Err(e) => return Ran::Failed(e.to_string()),
        }
        let over = started.elapsed() >= limit;
        if over || stop() {
            let _ = child.kill();
            let _ = child.wait();
            return if over { Ran::TimedOut } else { Ran::Stopped };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that runs for half a minute, in no console of this one's: a Ctrl+C there (a run
    /// of the tests ended, another test's program) ended it too, before the wait did.
    fn slow() -> Command {
        if cfg!(windows) {
            let mut s = Command::new("ping");
            s.args(["-n", "30", "127.0.0.1"]);
            #[cfg(windows)]
            std::os::windows::process::CommandExt::creation_flags(&mut s, 0x0800_0000); // CREATE_NO_WINDOW
            s
        } else {
            let mut s = Command::new("sleep");
            s.arg("30");
            s
        }
    }

    /// Every program the update runs has a bound, and Cancel ends it.
    #[test]
    fn a_program_that_runs_on_is_ended() {
        let mut quick = if cfg!(windows) {
            let mut q = Command::new("cmd");
            q.args(["/c", "echo oops 1>&2 & exit 3"]);
            q
        } else {
            let mut q = Command::new("sh");
            q.args(["-c", "echo oops >&2; exit 3"]);
            q
        };
        match run_bounded(&mut quick, Duration::from_secs(20), &|| false) {
            Ran::Exited(Some(3), err) => assert!(err.contains("oops"), "{err:?}"),
            other => panic!("{other:?}"),
        }
        let t = Instant::now();
        assert_eq!(
            run_bounded(&mut slow(), Duration::from_millis(300), &|| false),
            Ran::TimedOut
        );
        assert!(t.elapsed() < Duration::from_secs(10));
        assert_eq!(
            run_bounded(&mut slow(), Duration::from_secs(20), &|| true),
            Ran::Stopped
        );
        assert!(matches!(
            run_bounded(
                &mut Command::new("no-such-program-ddm"),
                Duration::from_secs(1),
                &|| false
            ),
            Ran::Failed(_)
        ));
    }
}
