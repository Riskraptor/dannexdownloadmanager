//! The memory a freeze or a crash happened with, in plain words: how full the system's memory
//! was, and whether running out of it is what stopped DDM (#11: a window that waited 8 s for a
//! thread to start; an abort, 0xc0000409, seconds after Windows warned of low virtual memory).
//!
//! A system runs out of memory two ways. What programs have asked it to hold reaches what its
//! memory and page file (swap) can hold, Windows' commit limit: a new request fails, and a Rust
//! program whose request fails stops at once. Or its physical memory is nearly all in use: it
//! keeps moving programs' memory to the disk and back, and every program waits on that.

use crate::analyze::Analysis;
use crate::protocol::{Kind, Memory, Notes};

/// How short of memory the system was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Short {
    /// Out of it: the commit limit reached, or the physical memory all in use.
    Out,
    /// Nearly out.
    Nearly,
}

/// The commit limit's share in use from which the system is out of memory, and nearly.
const COMMIT_OUT: f64 = 0.95;
const COMMIT_NEARLY: f64 = 0.90;
/// The physical memory's share free at most which the system is out of it, and nearly.
const FREE_OUT: f64 = 0.02;
const FREE_NEARLY: f64 = 0.05;

/// Windows' fast fail (`__fastfail`): how Rust's abort ends a program on Windows, a failed
/// allocation's included (fail-fast code 7, FAST_FAIL_FATAL_APP_EXIT). No crash handler sees it.
pub const FAST_FAIL: u32 = 0xc000_0409;

/// How short of memory `m` says the system was; None when it had enough.
pub fn short(m: &Memory) -> Option<Short> {
    if m.total == 0 {
        return None;
    }
    let free = m.available as f64 / m.total as f64;
    let commit = m.commit_share().unwrap_or(0.0);
    if commit >= COMMIT_OUT || free <= FREE_OUT {
        Some(Short::Out)
    } else if commit >= COMMIT_NEARLY || free <= FREE_NEARLY {
        Some(Short::Nearly)
    } else {
        None
    }
}

/// A size as people read it: "312 MB", "15.8 GB".
pub fn size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else {
        format!("{:.0} MB", b / MB)
    }
}

/// The system's name in a sentence ("Windows"; "The system" when unknown).
fn system(os: &str) -> &str {
    if os.is_empty() { "The system" } else { os }
}

/// What backs the memory on the disk.
fn backing(os: &str) -> &'static str {
    if os == "Windows" { "page file" } else { "swap" }
}

/// `m` in one line: "97% in use, 410 MB of 15.8 GB free; 22.1 of 22.4 GB committed (memory and
/// page file); DDM's own 312 MB".
pub fn describe(m: &Memory, os: &str) -> String {
    let mut s = format!(
        "{}% in use, {} of {} free",
        m.load(),
        size(m.available),
        size(m.total)
    );
    if let (Some(c), Some(l)) = (m.committed, m.commit_limit) {
        s += &format!(
            "; {} of {} committed (memory and {})",
            size(c),
            size(l),
            backing(os)
        );
    }
    if let Some(p) = m.private {
        s += &format!("; DDM's own {}", size(p));
    }
    s
}

/// What a report leads with when the system was short of memory (`m`), or DDM's own request for
/// memory failed (`stopped`): what it was, and what that means. None otherwise.
pub fn lead(m: Option<&Memory>, os: &str, stopped: bool) -> Option<String> {
    let name = system(os);
    let how = m.and_then(|m| short(m).map(|s| (m, s)));
    let mut s = match how {
        Some((m, Short::Out)) if m.commit_share().is_some_and(|c| c >= COMMIT_OUT) => format!(
            "{name} was out of memory: programs had asked for {} of the {} its memory and {} can hold, so new requests for memory could fail, and it kept moving memory to the disk and back, which every program waited on, DDM too.",
            size(m.committed.unwrap_or(0)),
            size(m.commit_limit.unwrap_or(0)),
            backing(os)
        ),
        Some((m, Short::Out)) => format!(
            "{name} was out of memory: only {} of its {} were free, so it kept moving programs' memory to the disk and back, which every program waited on, DDM too.",
            size(m.available),
            size(m.total)
        ),
        Some((m, Short::Nearly)) => {
            let committed = match (m.committed, m.commit_limit) {
                (Some(c), Some(l)) => format!(", {} of {} committed", size(c), size(l)),
                _ => String::new(),
            };
            format!(
                "{name} was nearly out of memory ({} of {} free{committed}): it was moving programs' memory to the disk and back, which every program waited on, DDM too.",
                size(m.available),
                size(m.total)
            )
        }
        None if stopped => format!("{name} was out of memory."),
        None => return None,
    };
    if stopped {
        s += " DDM asked for memory and got none, so it had to stop at once.";
    }
    let more = if os == "Windows" {
        ", or a larger page file,"
    } else {
        ""
    };
    s += &format!(" Most likely not a bug in DDM: closing other programs{more} helps.");
    Some(s)
}

/// Whether DDM stopped because a request of its for memory failed, as far as the evidence goes:
/// a panic that says so (a thread that couldn't start for want of memory), Rust's handler of a
/// failed allocation on the stack, or the abort it ends in (Windows' fast fail) while the system
/// was short of memory.
pub fn ran_out(kind: Kind, notes: &Notes, analysis: Option<&Analysis>) -> bool {
    let short_then = notes.memory.as_ref().and_then(short).is_some();
    match kind {
        Kind::Panic => notes
            .panic
            .as_ref()
            .is_some_and(|p| says_out_of_memory(&p.message)),
        Kind::Crash => analysis.is_some_and(|a| {
            on_failed_allocation(a) || (a.reason.as_deref().is_some_and(is_abort) && short_then)
        }),
        Kind::Exit => notes.exit_code == Some(FAST_FAIL) && short_then,
        Kind::Freeze => false,
    }
}

/// A message that says memory couldn't be had: a thread that couldn't start ("Not enough memory
/// resources are available", kind OutOfMemory), the page file too small (1455), Linux's ENOMEM,
/// Rust's "memory allocation of N bytes failed".
pub fn says_out_of_memory(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    [
        "outofmemory",
        "out of memory",
        "not enough memory",
        "memory allocation of",
        "paging file is too small",
        "cannot allocate memory",
    ]
    .iter()
    .any(|w| m.contains(w))
}

/// Windows' fast fail: Rust's abort (and a failed allocation's end) on Windows.
fn is_abort(reason: &str) -> bool {
    let r = reason.to_ascii_uppercase();
    r.contains("STACK_BUFFER_OVERRUN") || r.contains("FAST_FAIL") || r.contains("0XC0000409")
}

/// Rust's handler of a failed allocation on the stack of the thread the dump was taken for.
fn on_failed_allocation(a: &Analysis) -> bool {
    const HANDLERS: &[&str] = &[
        "handle_alloc_error",
        "rust_oom",
        "__rg_oom",
        "__rdl_oom",
        "alloc_error_hook",
    ];
    a.requesting.and_then(|id| a.thread(id)).is_some_and(|t| {
        t.frames.iter().any(|f| {
            f.function
                .as_deref()
                .is_some_and(|n| HANDLERS.iter().any(|h| n.contains(h)))
        })
    })
}

/// What an exit code says, in words: a fast fail is Rust's abort.
pub fn exit_words(code: u32) -> String {
    if code == FAST_FAIL {
        format!(
            "It ended with code {code:#x}: it stopped itself at once (a fast fail), as a Rust program does when it can't go on, most often when it asked for memory and got none."
        )
    } else {
        format!("It ended with code {code:#x}.")
    }
}

/// A crash while Windows read a page of DDM's memory or program back from the disk (an in-page
/// error): the disk failed or stopped answering (a drive reset under load), not DDM's code.
pub fn in_page_error(reason: &str) -> bool {
    reason
        .to_ascii_uppercase()
        .starts_with("EXCEPTION_IN_PAGE_ERROR")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze::{Frame, Thread};
    use crate::protocol::Panic;

    const GB: u64 = 1 << 30;
    const MB: u64 = 1 << 20;

    fn mem(available: u64, committed: u64, limit: u64) -> Memory {
        Memory {
            total: 16 * GB,
            available,
            committed: Some(committed),
            commit_limit: Some(limit),
            private: Some(312 * MB),
        }
    }

    #[test]
    fn short_of_memory_by_its_commit_or_its_free_memory() {
        // Plenty: 6 GB free, half the limit committed.
        assert_eq!(short(&mem(6 * GB, 12 * GB, 24 * GB)), None);
        // The commit limit nearly reached, memory free: nearly, then out.
        assert_eq!(short(&mem(4 * GB, 22 * GB, 24 * GB)), Some(Short::Nearly));
        assert_eq!(short(&mem(4 * GB, 23 * GB, 24 * GB)), Some(Short::Out));
        // Little physical memory free, commit fine: nearly, then out.
        assert_eq!(short(&mem(600 * MB, 12 * GB, 24 * GB)), Some(Short::Nearly));
        assert_eq!(short(&mem(200 * MB, 12 * GB, 24 * GB)), Some(Short::Out));
        // No commit limit known (macOS): by its free memory alone.
        let mac = Memory {
            committed: None,
            commit_limit: None,
            ..mem(200 * MB, 0, 0)
        };
        assert_eq!(short(&mac), Some(Short::Out));
        assert_eq!(short(&Memory::default()), None, "nothing measured");
    }

    #[test]
    fn the_lead_says_what_ran_out_and_what_it_means() {
        let out = lead(Some(&mem(4 * GB, 23 * GB, 24 * GB)), "Windows", false).unwrap();
        assert!(
            out.starts_with("Windows was out of memory: programs had asked for 23.0 GB of the 24.0 GB its memory and page file can hold"),
            "{out}"
        );
        assert!(out.contains(
            "Most likely not a bug in DDM: closing other programs, or a larger page file, helps."
        ));
        let phys = lead(Some(&mem(200 * MB, 12 * GB, 24 * GB)), "Linux", false).unwrap();
        assert!(
            phys.starts_with("Linux was out of memory: only 200 MB of its 16.0 GB were free"),
            "{phys}"
        );
        assert!(!phys.contains("page file"));
        let nearly = lead(Some(&mem(600 * MB, 12 * GB, 24 * GB)), "Windows", false).unwrap();
        assert!(
            nearly.starts_with(
                "Windows was nearly out of memory (600 MB of 16.0 GB free, 12.0 GB of 24.0 GB committed)"
            ),
            "{nearly}"
        );
        // Enough memory: nothing to lead with, unless DDM's request failed.
        assert_eq!(
            lead(Some(&mem(6 * GB, 12 * GB, 24 * GB)), "Windows", false),
            None
        );
        assert_eq!(lead(None, "", false), None);
        let stopped = lead(None, "", true).unwrap();
        assert!(
            stopped.starts_with("The system was out of memory. DDM asked for memory and got none"),
            "{stopped}"
        );
    }

    #[test]
    fn the_line_for_the_report() {
        assert_eq!(
            describe(&mem(410 * MB, 22 * GB, 24 * GB), "Windows"),
            "97% in use, 410 MB of 16.0 GB free; 22.0 GB of 24.0 GB committed (memory and page file); DDM's own 312 MB"
        );
    }

    fn crash_on(frames: &[&str], reason: &str) -> Analysis {
        Analysis {
            reason: Some(reason.into()),
            requesting: Some(5),
            threads: vec![Thread {
                id: 5,
                name: Some("library".into()),
                frames: frames
                    .iter()
                    .map(|f| Frame {
                        function: Some((*f).into()),
                        ..Default::default()
                    })
                    .collect(),
            }],
            ..Default::default()
        }
    }

    /// The evidence decides: a failed allocation's handler on the stack, a panic that says so,
    /// an abort (or an exit by fast fail) while the system was short of memory. An abort with
    /// memory to spare is no proof.
    #[test]
    fn running_out_is_named_where_the_evidence_says_so() {
        let abort = "EXCEPTION_STACK_BUFFER_OVERRUN / FAST_FAIL_FATAL_APP_EXIT";
        let short_then = Notes {
            memory: Some(mem(4 * GB, 23 * GB, 24 * GB)),
            ..Default::default()
        };
        let plenty = Notes {
            memory: Some(mem(6 * GB, 12 * GB, 24 * GB)),
            ..Default::default()
        };
        let handler = crash_on(
            &[
                "std::process::abort",
                "std::alloc::rust_oom",
                "alloc::alloc::handle_alloc_error",
                "alloc::raw_vec::RawVecInner::reserve",
            ],
            abort,
        );
        assert!(ran_out(Kind::Crash, &plenty, Some(&handler)));
        let bare = crash_on(&["std::process::abort"], abort);
        assert!(ran_out(Kind::Crash, &short_then, Some(&bare)));
        assert!(!ran_out(Kind::Crash, &plenty, Some(&bare)));
        let segv = crash_on(
            &["dannexdownloadmanager::x"],
            "EXCEPTION_ACCESS_VIOLATION_READ",
        );
        assert!(!ran_out(Kind::Crash, &short_then, Some(&segv)));

        let spawn = Notes {
            panic: Some(Panic {
                message: "failed to spawn thread: Os { code: 8, kind: OutOfMemory, message: \"Not enough memory resources are available to process this command.\" }".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(ran_out(Kind::Panic, &spawn, None));
        let bug = Notes {
            panic: Some(Panic {
                message: "index out of bounds".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(!ran_out(Kind::Panic, &bug, None));

        let exit = |code, notes: &Notes| {
            let mut n = notes.clone();
            n.exit_code = Some(code);
            ran_out(Kind::Exit, &n, None)
        };
        assert!(exit(FAST_FAIL, &short_then));
        assert!(!exit(FAST_FAIL, &plenty));
        assert!(!exit(1, &short_then));
        assert!(exit_words(FAST_FAIL).contains("a fast fail"));
    }
}
