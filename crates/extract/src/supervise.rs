//! 7-Zip run as a program of its own and watched while it runs: a cancel ends it within a
//! moment, and so does more in the folder it writes into than the limits allow, or a drive that
//! is nearly full. Its error output is read on a thread of its own (a full pipe would stall it).

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::{Error, Limits};

/// How often a running program is checked for a cancel and for its end.
const BEAT: Duration = Duration::from_millis(50);
/// How often what it wrote is looked at, at most; a folder that takes long to look through is
/// looked at less often ([`REST`] times as long between two looks).
const LOOK: Duration = Duration::from_millis(250);
const REST: u32 = 5;
/// The most of its error output that is kept.
const KEPT: u64 = 1 << 20;

/// Run `cmd` until it ends: how it ended, and its error output. `line` is written to its
/// standard input, which is then closed (the password it asks for). `cancel`, or an error from
/// `look` (called while it runs, and once more when it has ended), ends it: it is gone when this
/// returns, whatever the answer.
pub(crate) fn run(
    mut cmd: Command,
    line: Option<&str>,
    cancel: Option<&AtomicBool>,
    look: &mut dyn FnMut() -> Result<(), Error>,
) -> Result<(ExitStatus, String), Error> {
    let stopped = || cancel.is_some_and(|c| c.load(Ordering::Relaxed));
    if stopped() {
        return Err(Error::Cancelled);
    }
    cmd.stdin(match line {
        Some(_) => Stdio::piped(),
        None => Stdio::null(),
    })
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    // No console window flashing up for it.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn()?;
    if let (Some(line), Some(mut stdin)) = (line, child.stdin.take()) {
        // One line, then the end: asked a second time it finds nothing, and stops.
        let _ = writeln!(stdin, "{line}");
    }
    let errors = child.stderr.take();
    std::thread::scope(|scope| {
        let errors = scope.spawn(move || {
            let mut kept = Vec::new();
            if let Some(mut pipe) = errors {
                let _ = pipe.by_ref().take(KEPT).read_to_end(&mut kept);
                // The rest is read all the same, so it never waits for room in the pipe.
                let _ = std::io::copy(&mut pipe, &mut std::io::sink());
            }
            String::from_utf8_lossy(&kept).into_owned()
        });
        let status = watch(&mut child, &stopped, look);
        if status.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let errors = errors.join().unwrap_or_default();
        status.map(|s| (s, errors))
    })
}

fn watch(
    child: &mut Child,
    stopped: &dyn Fn() -> bool,
    look: &mut dyn FnMut() -> Result<(), Error>,
) -> Result<ExitStatus, Error> {
    let mut next = Instant::now() + LOOK;
    loop {
        if stopped() {
            return Err(Error::Cancelled);
        }
        if let Some(status) = child.try_wait()? {
            // What it wrote right before it ended counts as well.
            look()?;
            return Ok(status);
        }
        if Instant::now() >= next {
            let began = Instant::now();
            look()?;
            next = Instant::now() + LOOK.max(began.elapsed() * REST);
        }
        std::thread::sleep(BEAT);
    }
}

/// The bytes of the files under `root` and its entries (files, folders, anything else), links
/// never followed; the error as soon as they pass `limits`. An entry that goes away meanwhile
/// (the program still writes) is passed over.
pub(crate) fn weigh(root: &Path, limits: Limits) -> Result<(u64, u64), Error> {
    let (mut bytes, mut entries) = (0u64, 0u64);
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(inside) = fs::read_dir(&dir) else {
            continue;
        };
        for e in inside.flatten() {
            let path = e.path();
            let Ok(m) = fs::symlink_metadata(&path) else {
                continue;
            };
            entries += 1;
            if m.is_file() {
                bytes = bytes.saturating_add(m.len());
            } else if m.is_dir() {
                todo.push(path);
            }
            if entries > limits.entries {
                return Err(Error::TooMany);
            }
            if bytes > limits.total {
                return Err(Error::TooBig {
                    would: bytes,
                    limit: limits.total,
                });
            }
        }
    }
    Ok((bytes, entries))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Not a test of its own: the program the tests below watch is this test program again,
    /// told what to do by `DDM_TEST_STAND_IN`. Run as a test it returns at once.
    #[test]
    fn stand_in() {
        match std::env::var("DDM_TEST_STAND_IN").as_deref() {
            // Waits a minute.
            Ok("sleep") => std::thread::sleep(Duration::from_secs(60)),
            // Fills the folder it runs in until it is ended.
            Ok("fill") => {
                for n in 0..6000 {
                    fs::write(format!("part-{n}"), [0u8; 64 * 1024]).unwrap();
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            // Says on its error output what it was given on its input.
            Ok("echo") => {
                let mut line = String::new();
                std::io::stdin().read_line(&mut line).unwrap();
                eprintln!("got <{}>", line.trim_end());
            }
            _ => {}
        }
    }

    fn stand_in_as(what: &str) -> Command {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", "supervise::tests::stand_in", "--nocapture"])
            .env("DDM_TEST_STAND_IN", what);
        cmd
    }

    /// A program that would run a minute is gone within seconds of a cancel.
    #[test]
    fn a_cancel_ends_it() {
        let stop = AtomicBool::new(false);
        let began = Instant::now();
        let r = std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                stop.store(true, Ordering::Relaxed);
            });
            run(stand_in_as("sleep"), None, Some(&stop), &mut || Ok(()))
        });
        assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
        assert!(began.elapsed() < Duration::from_secs(30));
    }

    /// A cancel set before it starts: nothing is started (there is no such program).
    #[test]
    fn a_cancel_before_starts_nothing() {
        let stop = AtomicBool::new(true);
        let r = run(
            Command::new("ddm-no-such-program"),
            None,
            Some(&stop),
            &mut || Ok(()),
        );
        assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
    }

    /// A program that fills the drive is ended at the limit, not when it has finished.
    #[test]
    fn more_than_the_limit_ends_it() {
        let t = tempfile::tempdir().unwrap();
        let limits = Limits {
            total: 4 << 20,
            entries: 100_000,
            depth: 8,
        };
        let mut cmd = stand_in_as("fill");
        cmd.current_dir(t.path());
        let began = Instant::now();
        let r = run(cmd, None, None, &mut || weigh(t.path(), limits).map(|_| ()));
        assert!(matches!(r, Err(Error::TooBig { .. })), "{r:?}");
        assert!(began.elapsed() < Duration::from_secs(25));
        // It is gone: nothing more is written.
        let now = fs::read_dir(t.path()).unwrap().count();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), now);
    }

    /// The password reaches it on its standard input.
    #[test]
    fn a_line_goes_in_on_its_input() {
        let (status, errors) =
            run(stand_in_as("echo"), Some("made up"), None, &mut || Ok(())).unwrap();
        assert!(status.success());
        assert!(errors.contains("got <made up>"), "{errors}");
    }

    #[test]
    fn a_folder_is_weighed_up_to_the_limits() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir(t.path().join("d")).unwrap();
        fs::write(t.path().join("d").join("a"), [0u8; 4096]).unwrap();
        fs::write(t.path().join("b"), [0u8; 4096]).unwrap();
        let limits = |total, entries| Limits {
            total,
            entries,
            depth: 8,
        };
        assert_eq!(weigh(t.path(), limits(8192, 3)).unwrap(), (8192, 3));
        assert!(matches!(
            weigh(t.path(), limits(8191, 3)),
            Err(Error::TooBig { limit: 8191, .. })
        ));
        assert!(matches!(
            weigh(t.path(), limits(8192, 2)),
            Err(Error::TooMany)
        ));
    }
}
