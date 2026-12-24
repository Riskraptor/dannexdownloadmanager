//! Linux and macOS: a helper and all it starts as a process group of their own, ended whole, as
//! Windows' job does (`child::new_job`). The helpers' one-file builds are launchers whose child
//! does the work, with ffmpeg under it: ending the launcher alone left a paused video coming down,
//! filling the disk and the line.
//!
//! When DDM itself ends, in any way (a crash, a kill), its groups end too: a small shell of its
//! own waits on a pipe DDM holds, told each group as it starts and ends, and ends those left when
//! the pipe closes.

use super::*;
use std::io::Write;

/// Reads `+ <group>` and `- <group>`; at the end of them ends the groups left.
const WATCH: &str = r#"trap '' HUP INT TERM
all=' '
while read -r what group; do
  case $what in
    +) all="$all$group " ;;
    -) case $all in *" $group "*) all="${all%%" $group "*} ${all#*" $group "}" ;; esac ;;
  esac
done
for group in $all; do kill -s KILL -- "-$group" 2>/dev/null; done
"#;

/// The pipe to the watching shell, started with the first helper. Err: it couldn't be.
static WATCHER: Mutex<Option<Result<std::process::ChildStdin, ()>>> = Mutex::new(None);

fn watcher() -> Result<std::process::ChildStdin, ()> {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", WATCH])
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Not DDM's group: a Ctrl+C in its terminal ends DDM, and the shell after it.
        .process_group(0);
    match cmd.spawn() {
        Ok(mut child) => child.stdin.take().ok_or(()),
        Err(e) => {
            tracing::warn!("helpers: nothing to end them if DDM is ended: {e}");
            Err(())
        }
    }
}

fn say(what: char, group: u32) {
    let mut slot = WATCHER.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(pipe) = slot.get_or_insert_with(watcher)
        && writeln!(pipe, "{what} {group}").is_err()
    {
        // The shell is gone (ended by someone): another one, for what starts from now on.
        *slot = None;
    }
}

/// `cmd`'s process to lead a group of its own.
pub(super) fn lead(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

/// Group `group` (its first process's id) runs.
pub(super) fn started(group: u32) {
    say('+', group);
}

/// Group `group` is over.
pub(super) fn over(group: u32) {
    say('-', group);
}

/// How the first process of `group` ended, if it has. Only looked at: it stays there, ended, and
/// the group's number with it, until it is waited for.
pub(super) fn ended(group: u32) -> std::io::Result<Option<std::process::ExitStatus>> {
    use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
    use std::os::unix::process::ExitStatusExt;
    let pid = i32::try_from(group).ok().and_then(Pid::from_raw);
    let pid = pid.ok_or_else(|| std::io::Error::other("no process"))?;
    let look = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    let Some(status) = rustix::io::retry_on_intr(|| waitid(WaitId::Pid(pid), look))? else {
        return Ok(None);
    };
    // As `wait` words it: the signal, or the exit code in the byte above.
    let raw = match (status.terminating_signal(), status.exit_status()) {
        (Some(signal), _) => signal,
        (None, code) => (code.unwrap_or(0) & 0xff) << 8,
    };
    Ok(Some(std::process::ExitStatus::from_raw(raw)))
}

/// Every process of `group` ended at once (what a stopped run left is continued by the next one).
pub(super) fn end(group: u32) {
    use rustix::process::{Pid, Signal, kill_process_group};
    if let Some(pid) = i32::try_from(group).ok().and_then(Pid::from_raw)
        // Never "every process there is".
        && pid != Pid::INIT
    {
        let _ = kill_process_group(pid, Signal::KILL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(pid: u32) -> bool {
        let pid = rustix::process::Pid::from_raw(pid as i32).unwrap();
        rustix::process::test_kill_process(pid).is_ok()
    }

    fn gone_within(pid: u32, d: Duration) -> bool {
        let end = Instant::now() + d;
        while Instant::now() < end {
            if !runs(pid) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// The watching shell ends the groups it was told of when the pipe closes (DDM gone), and
    /// not those that were over before.
    #[test]
    fn what_ddm_started_ends_with_it() {
        let start = || {
            let mut cmd = Command::new("/bin/sleep");
            cmd.arg("60");
            lead(&mut cmd);
            cmd.spawn().unwrap()
        };
        let (mut left, mut over) = (start(), start());
        let mut pipe = watcher().unwrap();
        writeln!(pipe, "+ {}\n+ {}\n- {}", left.id(), over.id(), over.id()).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!(matches!(left.try_wait(), Ok(None)));
        drop(pipe);
        let end = Instant::now() + Duration::from_secs(10);
        while matches!(left.try_wait(), Ok(None)) {
            assert!(Instant::now() < end, "still runs");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(matches!(over.try_wait(), Ok(None)), "ended too");
        over.kill().unwrap();
        over.wait().unwrap();
    }

    /// A launcher's child ends with it, when stopped and when the run is dropped.
    #[test]
    fn a_launcher_s_child_ends_with_it() {
        for stopped in [true, false] {
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", "sleep 60 & echo $!; wait"]);
            let mut s = spawn(cmd, "launcher").unwrap();
            let out = s.stdout();
            let mut line = String::new();
            BufReader::new(out).read_line(&mut line).unwrap();
            let child: u32 = line.trim().parse().unwrap();
            assert!(runs(child));
            if stopped {
                s.end();
            }
            drop(s);
            assert!(gone_within(child, Duration::from_secs(10)), "{stopped}");
        }
    }

    /// What a helper left running when it ended by itself ends once DDM is done with it, though
    /// it holds nothing of the helper's; how the helper ended is told as often as it's asked.
    #[test]
    fn what_a_helper_left_ends_after_it() {
        for (script, code, signal) in [
            ("sleep 60 >/dev/null 2>&1 & echo $!; exit 3", Some(3), None),
            (
                "sleep 60 >/dev/null 2>&1 & echo $!; kill -9 $$",
                None,
                Some(9),
            ),
        ] {
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", script]);
            let mut s = spawn(cmd, "launcher").unwrap();
            let mut line = String::new();
            BufReader::new(s.stdout()).read_line(&mut line).unwrap();
            let left: u32 = line.trim().parse().unwrap();
            let end = Instant::now() + Duration::from_secs(10);
            let status = loop {
                if let Some(status) = s.try_wait().unwrap() {
                    break status;
                }
                assert!(Instant::now() < end, "still runs");
                std::thread::sleep(Duration::from_millis(20));
            };
            use std::os::unix::process::ExitStatusExt;
            assert_eq!((status.code(), status.signal()), (code, signal));
            assert_eq!(s.try_wait().unwrap(), Some(status));
            assert!(runs(left), "ended before DDM was done with it");
            drop(s);
            assert!(gone_within(left, Duration::from_secs(10)), "{script}");
        }
    }
}
