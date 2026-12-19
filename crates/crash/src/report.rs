//! The text of a report, in the manner of Minecraft's: what happened, the stack of the thread that
//! crashed or froze, what DDM was doing, the system, then every other thread and the modules.
//! English on purpose: it is read by whoever fixes the bug, whatever language DDM speaks.
//!
//! Nothing personal on purpose: the home folder shows as `~`, DDM's state is counts only (no
//! addresses or file names), and the log's lines come without theirs (`private`). A panic's
//! message can hold text the user typed; the report window shows all of it before anything is
//! sent.

use std::fmt::Write as _;
use std::path::Path;

use crate::analyze::{Analysis, Frame, Thread};
use crate::protocol::{Kind, Notes};

/// Frames of a thread shown in full; other threads show this many.
const OTHER_THREAD_FRAMES: usize = 12;

/// The title of the report's log, and of its system's details (a cut report keeps them).
pub const LOG_TITLE: &str = "-- What DDM was doing (its log) --";
pub const SYSTEM_TITLE: &str = "-- System details --";

/// Everything a report is made from.
#[derive(Clone, Debug, Default)]
pub struct Input<'a> {
    pub kind: Option<Kind>,
    /// When it happened (RFC 3339, UTC).
    pub time: String,
    pub notes: Notes,
    pub analysis: Option<&'a Analysis>,
    pub log_tail: Vec<String>,
    /// The dump's file name, when there is one.
    pub dump: Option<String>,
    /// The stacks are a freeze's sample, taken this many seconds into it: its own dump came
    /// after the window answered again ([`Notes::sample`]).
    pub early: Option<u64>,
}

/// One line that changes with each report (Minecraft's has its jokes; ours stay kind).
const SORRY: &[&str] = &[
    "Sorry about that.",
    "That wasn't supposed to happen.",
    "Even download managers have bad days.",
    "This one is on us.",
    "Thank you for sending this; it helps.",
];

pub fn text(input: &Input, home: Option<&Path>) -> String {
    let kind = input.kind.unwrap_or(Kind::Crash);
    let mut s = String::new();
    let _ = writeln!(s, "---- Dannex Download Manager crash report ----");
    let n = input.time.bytes().map(usize::from).sum::<usize>();
    // Not "on us" when the graphics driver or a busy computer held DDM up.
    let sorry: Vec<&str> = SORRY
        .iter()
        .copied()
        .filter(|l| !(not_ours(kind, input) && l.contains("on us")))
        .collect();
    let _ = writeln!(s, "// {}", sorry[n % sorry.len()]);
    let _ = writeln!(s);
    let _ = writeln!(s, "Time: {}", input.time);
    let _ = writeln!(s, "Description: {}", description(kind, &input.notes));
    let _ = writeln!(s, "Signature: {}", signature(kind, input));
    if let Some(d) = &input.dump {
        let _ = writeln!(s, "Dump: {d}");
    }
    // What draws, and why, at the top: a freeze or a crash inside a graphics driver is read from
    // it, and the end of a long report is what a size limit cuts (#280).
    if let Some(r) = input.notes.session.as_ref().map(|ss| &ss.renderer)
        && !r.is_empty()
    {
        let _ = writeln!(s, "Drawing with: {r}");
    }
    let _ = writeln!(s);

    // What went wrong: first, a system out of memory, which explains what follows (#11).
    if let Some(lead) = out_of_memory(kind, input)
        .then(|| crate::memory::lead(memory_of(kind, input), os(input), kind != Kind::Freeze))
        .flatten()
    {
        let _ = writeln!(s, "{lead}");
    }
    match kind {
        Kind::Panic => {
            if let Some(p) = &input.notes.panic {
                let _ = writeln!(s, "{}", p.message);
                let _ = writeln!(s, "  at {}", p.location);
                let _ = writeln!(s, "  thread: {}", p.thread);
            }
        }
        Kind::Freeze => {
            match &input.notes.freeze {
                Some(f) if f.seconds > 0 && over_before_snapshot(kind, input) => {
                    let ran = f
                        .busy
                        .map(|b| {
                            format!(
                                " Its thread ran {:.1} of {:.1} s while it did not answer.",
                                b.cpu_ms as f64 / 1000.0,
                                b.wall_ms as f64 / 1000.0
                            )
                        })
                        .unwrap_or_default();
                    let _ = writeln!(
                        s,
                        "The window did not answer for {} s, but it was back to waiting for events when this snapshot was taken, so the stacks below don't show what held it.{ran}",
                        f.seconds
                    );
                }
                Some(f) if f.seconds > 0 => {
                    if let Some(at) = input.early {
                        let _ = writeln!(
                            s,
                            "The window was answering again when the freeze's own snapshot was taken, so the stacks below are from the one taken {at} s in, while it still did not answer."
                        );
                    }
                    let top = key_thread(kind, input).and_then(|t| t.frames.first());
                    let secs = |ms: u64| format!("{:.1}", ms as f64 / 1000.0);
                    let driver = driver_on_top(kind, input);
                    let why = if let Some(d) = driver {
                        format!(
                            ". Its thread was inside the graphics driver, {d}{}: the driver didn't finish what DDM asked of it, as when the graphics card wakes from sleep or recovers from an error. {DRIVER_ADVICE}",
                            f.busy
                                .map(|b| format!(
                                    " (it ran {} of {} s)",
                                    secs(b.cpu_ms),
                                    secs(b.wall_ms)
                                ))
                                .unwrap_or_default()
                        )
                    } else {
                        match (stuck(f, top, main_module(input)), f.busy) {
                            (Some(Stuck::Running), Some(b)) => format!(
                                ". Its thread ran all along ({} of {} s): an endless or very long loop.",
                                secs(b.cpu_ms),
                                secs(b.wall_ms)
                            ),
                            (Some(Stuck::Waiting), Some(b)) => format!(
                                ". Its thread was waiting (it ran {} of {} s): a deadlock, or a wait on the disk or the network.",
                                secs(b.cpu_ms),
                                secs(b.wall_ms)
                            ),
                            (Some(Stuck::Starved), Some(b)) => format!(
                                ". Its thread ran only {} of {} s, and not in a wait: the computer was too busy to run DDM, or slow to load it from disk{}. Most likely not a bug in DDM.",
                                secs(b.cpu_ms),
                                secs(b.wall_ms),
                                b.faults
                                    .map(|n| format!(" ({n} page faults meanwhile)"))
                                    .unwrap_or_default()
                            ),
                            (_, Some(b)) => format!(
                                ". Its thread ran {} of {} s.",
                                secs(b.cpu_ms),
                                secs(b.wall_ms)
                            ),
                            (_, None) => " (a deadlock or an endless loop).".to_owned(),
                        }
                    };
                    let _ = writeln!(
                        s,
                        "The window did not answer for {} s: one frame never finished{why}",
                        f.seconds
                    );
                }
                _ => {
                    let _ = writeln!(
                        s,
                        "A dump asked for while DDM was running (a freeze or a panic): the window thread first."
                    );
                }
            }
            if input.notes.recovered {
                let _ = writeln!(s, "It answered again later.");
            }
        }
        Kind::Crash => {
            if let Some(a) = input.analysis {
                let _ = writeln!(
                    s,
                    "{} at {:#x}",
                    a.reason.as_deref().unwrap_or("Crash"),
                    a.address.unwrap_or(0)
                );
            }
            if let Some(d) = driver_on_top(kind, input) {
                let _ = writeln!(
                    s,
                    "It happened inside the graphics driver, {d}. {DRIVER_ADVICE}"
                );
            }
            if input
                .analysis
                .and_then(|a| a.reason.as_deref())
                .is_some_and(crate::memory::in_page_error)
            {
                let _ = writeln!(
                    s,
                    "{} couldn't read a page of DDM's memory or program back from the disk: the disk failed or stopped answering, as a drive does when it resets under load. Most likely not a bug in DDM.",
                    system_name(input)
                );
            }
        }
        Kind::Exit => {
            let _ = writeln!(
                s,
                "DDM ended without closing normally, and no crash was caught (it may have been ended from outside, or the system stopped it)."
            );
            if let Some(code) = input.notes.exit_code {
                let _ = writeln!(s, "{}", crate::memory::exit_words(code));
            }
        }
    }
    let _ = writeln!(s);

    // The thread that matters.
    let key = key_thread(kind, input);
    if let Some(t) = key {
        let what = if kind == Kind::Freeze {
            "Window thread (frozen)"
        } else {
            "Thread that crashed"
        };
        let _ = writeln!(s, "-- {what}: {} --", thread_title(t));
        // A panic's from where it began (the panic hook and the dump request above it are ours).
        let from = if kind == Kind::Panic {
            panic_entry(&t.frames)
        } else {
            0
        };
        write_frames(&mut s, &t.frames[from..], usize::MAX);
        let _ = writeln!(s);
    } else if let Some(p) = &input.notes.panic
        && !p.backtrace.trim().is_empty()
    {
        let _ = writeln!(s, "-- Rust backtrace --");
        let _ = writeln!(s, "{}", p.backtrace.trim_end());
        let _ = writeln!(s);
    }

    // What DDM was doing.
    if !input.log_tail.is_empty() {
        let _ = writeln!(s, "{LOG_TITLE}");
        let _ = writeln!(s, "(names, addresses and folders left out)");
        for l in &input.log_tail {
            let _ = writeln!(s, "{}", crate::private::line(l));
        }
        let _ = writeln!(s);
    }

    // The system.
    let _ = writeln!(s, "{SYSTEM_TITLE}");
    if let Some(ss) = &input.notes.session {
        let _ = writeln!(s, "DDM: {} ({})", ss.version, ss.commit);
        let _ = writeln!(s, "Installed with: {}", ss.install);
        let _ = writeln!(s, "System: {} ({})", ss.os_version, ss.arch);
        let _ = writeln!(s, "Language: {}", ss.language);
        let _ = writeln!(s, "Theme: {}", if ss.dark { "dark" } else { "light" });
        let _ = writeln!(s, "Program: {}", ss.exe);
        if let Ok(now) = chrono::DateTime::parse_from_rfc3339(&input.time) {
            let up = now.timestamp() - ss.started;
            if up >= 0 {
                let _ = writeln!(s, "Running for: {}", duration(up as u64));
            }
        }
    }
    if let Some(a) = input.analysis {
        let _ = writeln!(
            s,
            "CPU: {} {} ({} cores)",
            a.cpu,
            a.cpu_info.as_deref().unwrap_or(""),
            a.cpu_count
        );
        let _ = writeln!(
            s,
            "OS (dump): {} {}",
            a.os,
            a.os_version.as_deref().unwrap_or("")
        );
    }
    if let Some(m) = memory_of(kind, input) {
        let _ = writeln!(s, "Memory: {}", crate::memory::describe(m, os(input)));
    }
    if let Some(code) = input.notes.exit_code {
        let _ = writeln!(s, "Exit code: {code:#x}");
    }
    if let Some(st) = &input.notes.state {
        let _ = writeln!(
            s,
            "Downloads: {} ({} running), queues: {}",
            st.downloads, st.running, st.queues
        );
        let _ = writeln!(s, "Windows open: {}", st.windows.join(", "));
        let _ = writeln!(s, "Display scale: {}", st.scale);
    }
    if let Some(a) = input.analysis
        && !a.missing_symbols.is_empty()
    {
        let _ = writeln!(s, "No symbols for: {}", a.missing_symbols.join(", "));
    }
    let _ = writeln!(s);

    // Every other thread (threads waiting in the same place, as a pool's idle workers do, once
    // with all their names), then the modules.
    if let Some(a) = input.analysis {
        let mut groups: Vec<(Vec<&Thread>, String)> = Vec::new();
        for t in &a.threads {
            if key.is_some_and(|k| k.id == t.id) {
                continue;
            }
            let shape: String = t
                .frames
                .iter()
                .take(OTHER_THREAD_FRAMES)
                .map(|f| f.function.as_deref().unwrap_or("?"))
                .collect::<Vec<_>>()
                .join("|");
            match groups.iter_mut().find(|g| g.1 == shape) {
                Some(g) => g.0.push(t),
                None => groups.push((vec![t], shape)),
            }
        }
        for (threads, _) in &groups {
            let names: Vec<String> = threads.iter().map(|t| thread_title(t)).collect();
            if names.len() == 1 {
                let _ = writeln!(s, "-- Thread {} --", names[0]);
            } else {
                let _ = writeln!(s, "-- {} threads: {} --", names.len(), names.join(", "));
            }
            write_frames(&mut s, &threads[0].frames, OTHER_THREAD_FRAMES);
            let _ = writeln!(s);
        }
        let _ = writeln!(s, "-- Modules --");
        for m in &a.modules {
            let _ = writeln!(
                s,
                "{:#014x}  {:<32} {:<16} {}",
                m.base,
                m.name,
                m.version.as_deref().unwrap_or(""),
                m.debug_id.as_deref().unwrap_or("")
            );
        }
    }
    scrub(&s, home)
}

/// The system's name as the session gave it ("Windows", "Linux", "macOS"; empty when unknown).
fn os<'i>(input: &'i Input) -> &'i str {
    input.notes.session.as_ref().map_or("", |s| s.os.as_str())
}

/// The system's name at the head of a sentence.
fn system_name(input: &Input) -> &'static str {
    match os(input) {
        "Windows" => "Windows",
        "Linux" => "Linux",
        "macOS" => "macOS",
        _ => "The system",
    }
}

/// The memory a report goes by: what the app measured as its window froze, else what the
/// monitor saw when the dump was asked for or the app ended.
fn memory_of<'i>(kind: Kind, input: &'i Input) -> Option<&'i crate::protocol::Memory> {
    let at_freeze = input
        .notes
        .freeze
        .as_ref()
        .filter(|_| kind == Kind::Freeze)
        .and_then(|f| f.memory.as_ref());
    at_freeze.or(input.notes.memory.as_ref())
}

/// Whether running out of memory is what the report leads with: a freeze whose thread didn't
/// run all along while the system was short of memory (it waited, or the system didn't run it),
/// or DDM stopped because a request of its for memory failed ([`crate::memory::ran_out`]).
pub fn out_of_memory(kind: Kind, input: &Input) -> bool {
    match kind {
        Kind::Freeze => input.notes.freeze.as_ref().is_some_and(|f| {
            let top = key_thread(kind, input).and_then(|t| t.frames.first());
            memory_of(kind, input)
                .and_then(crate::memory::short)
                .is_some()
                && stuck(f, top, main_module(input)) != Some(Stuck::Running)
        }),
        _ => crate::memory::ran_out(kind, &input.notes, input.analysis),
    }
}

/// A report made and saved.
#[derive(Clone, Debug)]
pub struct Made {
    pub kind: Kind,
    pub text: String,
    pub signature: String,
    /// It leads with the system out of memory ([`out_of_memory`]): the report window says so.
    pub out_of_memory: bool,
    /// The module of the graphics driver, or of the system's graphics, that the thread which froze
    /// or crashed was in ([`crate::driver::graphics_on_top`]): DDM's next start draws another way.
    pub graphics: Option<String>,
    /// The `.txt` beside the dump (or alone, with no dump).
    pub path: std::path::PathBuf,
    pub dump: Option<std::path::PathBuf>,
    pub analysis: Option<Analysis>,
    pub notes: Notes,
}

/// Read `dump` (none for an exit nothing caught), write the report beside it in `data`'s crashes
/// folder, and return it. `symbols`: Breakpad symbol stores to try (the release's, once fetched).
pub fn make(
    dump: Option<&Path>,
    kind: Kind,
    notes: Notes,
    data: &Path,
    symbols: &[std::path::PathBuf],
) -> Made {
    let Stacks {
        analysis,
        shown,
        early,
    } = stacks(kind, &notes, dump, |d| {
        crate::analyze::analyze(d, symbols)
            .map_err(|e| tracing::warn!("crash report: the dump couldn't be read: {e}"))
            .ok()
    });
    let input = Input {
        kind: Some(kind),
        time: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        notes: notes.clone(),
        analysis: analysis.as_ref(),
        log_tail: crate::logs::tail(data, 150),
        dump: shown
            .as_deref()
            .and_then(|d| d.file_name())
            .map(|n| n.to_string_lossy().into_owned()),
        early,
    };
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(std::path::PathBuf::from);
    let text = text(&input, home.as_deref());
    let signature = signature(kind, &input);
    let out_of_memory = out_of_memory(kind, &input);
    let graphics = key_thread(kind, &input)
        .filter(|_| matches!(kind, Kind::Freeze | Kind::Crash))
        .and_then(|t| crate::driver::graphics_on_top(&t.frames, main_module(&input)))
        .map(str::to_owned);
    let path = match dump {
        Some(d) => d.with_extension("txt"),
        None => {
            crate::monitor::crashes_dir(data).join(format!("{}.txt", crate::monitor::stem(kind)))
        }
    };
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let _ = std::fs::write(&path, &text);
    Made {
        kind,
        text,
        signature,
        out_of_memory,
        graphics,
        path,
        dump: shown,
        analysis,
        notes,
    }
}

/// The stacks a report shows.
struct Stacks {
    analysis: Option<Analysis>,
    /// The dump they are from.
    shown: Option<std::path::PathBuf>,
    /// From a freeze's sample, taken this many seconds into it.
    early: Option<u64>,
}

/// The dump's stacks, or a freeze's sample's when the dump came after the window answered again
/// and the sample shows it still busy (#14: the freeze's own dump showed only the wait for the
/// next event). `read`: a dump's analysis, None when it can't be read.
fn stacks(
    kind: Kind,
    notes: &Notes,
    dump: Option<&Path>,
    read: impl Fn(&Path) -> Option<Analysis>,
) -> Stacks {
    let analysis = dump.and_then(&read);
    if let Some(sample) = notes.sample.as_ref().filter(|_| kind == Kind::Freeze)
        && (analysis.is_none() || too_late(kind, notes, analysis.as_ref()))
        && let Some(a) = read(&sample.path)
        && !too_late(kind, notes, Some(&a))
    {
        return Stacks {
            analysis: Some(a),
            shown: Some(sample.path.clone()),
            early: Some(sample.seconds),
        };
    }
    Stacks {
        analysis,
        shown: dump.map(Path::to_path_buf),
        early: None,
    }
}

/// A freeze's dump taken after the window answered again ([`over_before_snapshot`]).
fn too_late(kind: Kind, notes: &Notes, analysis: Option<&Analysis>) -> bool {
    let probe = Input {
        kind: Some(kind),
        notes: notes.clone(),
        analysis,
        ..Input::default()
    };
    over_before_snapshot(kind, &probe)
}

/// The kind in a sentence.
pub fn description(kind: Kind, notes: &Notes) -> &'static str {
    match kind {
        Kind::Crash => "DDM crashed",
        Kind::Panic => "DDM hit an internal error and closed",
        Kind::Freeze if notes.recovered => "The window stopped responding (it recovered)",
        Kind::Freeze => "The window stopped responding",
        Kind::Exit => "DDM closed unexpectedly",
    }
}

/// A short, stable name for the problem, the same for every report of it (it finds the issue
/// already filed for it): the kind and the first of DDM's own functions on the stack that
/// matters ("freeze in dannexdownloadmanager::winui::combo_edit").
pub fn signature(kind: Kind, input: &Input) -> String {
    let main_module = main_module(input);
    // The system out of memory: one name for all of them, wherever DDM happened to be (a
    // graphics driver's wait keeps the driver's name, below).
    if out_of_memory(kind, input) && driver_on_top(kind, input).is_none() {
        return format!("{} while out of memory", kind.word());
    }
    // The freeze ended before the snapshot: its stack says nothing about it, and without this
    // every such report was filed under the start-up function that runs the event loop (#355).
    if over_before_snapshot(kind, input) {
        return format!("{} over before the snapshot", kind.word());
    }
    // Inside the graphics driver: one name per driver, whatever DDM was drawing.
    if let Some(d) = driver_on_top(kind, input) {
        return format!("{} in the graphics driver ({d})", kind.word());
    }
    // A computer too busy to run DDM: one name for all of them, wherever the thread happened to be.
    if let Some(f) = input.notes.freeze.as_ref().filter(|_| kind == Kind::Freeze) {
        let top = key_thread(kind, input).and_then(|t| t.frames.first());
        if stuck(f, top, main_module) == Some(Stuck::Starved) {
            return format!("{} while the computer was busy", kind.word());
        }
    }
    let ours = key_thread(kind, input).and_then(|t| {
        // A panic's stack starts in the panic hook (the reporter asking for the dump): what
        // panicked is below the last frame of Rust's panic machinery.
        let below = if kind == Kind::Panic {
            let e = panic_entry(&t.frames);
            (e..t.frames.len())
                .find(|&i| {
                    !t.frames[i]
                        .function
                        .as_deref()
                        .map(trim_function)
                        .is_some_and(|n| n.starts_with("std::") || n.starts_with("core::"))
                })
                .unwrap_or(e)
        } else {
            0
        };
        first_own_frame(&t.frames[below.min(t.frames.len())..], main_module)
    });
    let place = match (ours, &input.notes.panic) {
        (Some(f), _) => f,
        // No symbols: a panic still says where.
        (None, Some(p)) => strip_column(&p.location),
        (None, None) => key_thread(kind, input)
            .and_then(|t| t.frames.first())
            .map(|f| format!("{}+{:#x}", f.module.as_deref().unwrap_or("?"), f.offset))
            .unwrap_or_else(|| "unknown".to_owned()),
    };
    format!("{} in {place}", kind.word())
}

/// The program's own module (the dump's first).
fn main_module<'a>(input: &Input<'a>) -> Option<&'a str> {
    input
        .analysis
        .and_then(|a| a.modules.first())
        .map(|m| m.name.as_str())
}

/// What a report says after naming the graphics driver.
const DRIVER_ADVICE: &str =
    "Most likely not a bug in DDM; a newer graphics driver from the card's maker may help.";

/// The graphics driver a freeze or a crash happened in (a panic is Rust's, never the driver's):
/// the key thread's top frames are in it, above DDM's own ([`crate::driver::on_top`]).
fn driver_on_top<'a>(kind: Kind, input: &Input<'a>) -> Option<&'a str> {
    if !matches!(kind, Kind::Freeze | Kind::Crash) {
        return None;
    }
    let t = key_thread(kind, input)?;
    crate::driver::on_top(&t.frames, main_module(input))
}

/// Whether what held DDM up was outside it: the graphics driver, the system out of memory, or a
/// computer too busy to run it.
fn not_ours(kind: Kind, input: &Input) -> bool {
    driver_on_top(kind, input).is_some()
        || out_of_memory(kind, input)
        || input.notes.freeze.as_ref().is_some_and(|f| {
            kind == Kind::Freeze
                && stuck(
                    f,
                    key_thread(kind, input).and_then(|t| t.frames.first()),
                    main_module(input),
                ) == Some(Stuck::Starved)
        })
}

/// What a frozen window thread was doing, judged from the processor time it got and its top frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuck {
    /// It ran nearly all along: a loop that doesn't end, or a very long one.
    Running,
    /// It hardly ran and sits in a wait: a deadlock, or a wait on the disk or the network.
    Waiting,
    /// It hardly ran, yet sits in ordinary code: the computer didn't give it time, or was loading
    /// DDM's code from disk (a page fault stops a thread wherever it is).
    Starved,
}

/// Its share of the processor at least this: running. At most `STARVED_SHARE`, outside a wait:
/// starved. In between, or with too little measured, no verdict.
const RUNNING_SHARE: f64 = 0.6;
const STARVED_SHARE: f64 = 0.3;

pub fn stuck(
    f: &crate::protocol::Freeze,
    top: Option<&Frame>,
    main: Option<&str>,
) -> Option<Stuck> {
    let b = f.busy?;
    if b.wall_ms < 1000 {
        return None;
    }
    let share = b.cpu_ms as f64 / b.wall_ms as f64;
    if share >= RUNNING_SHARE {
        return Some(Stuck::Running);
    }
    let top = top?;
    match top.function.as_deref() {
        Some(n) if is_wait(n) => Some(Stuck::Waiting),
        Some(_) => (share <= STARVED_SHARE).then_some(Stuck::Starved),
        // Unnamed (no symbols): DDM's own module is ordinary code; a system module where the
        // thread hardly ran is almost always a wait (the system's waits live there).
        None if share > STARVED_SHARE => None,
        None if main.is_some() && top.module.as_deref() == main => Some(Stuck::Starved),
        // The C runtime's copies and compares (memcmp of an icon's first bytes, #663): never a
        // wait, so a thread that hardly ran there waited for its memory, loaded from disk.
        None if top.module.as_deref().is_some_and(is_memory_routines) => Some(Stuck::Starved),
        None => top.module.is_some().then_some(Stuck::Waiting),
    }
}

/// A module of the C runtime's memory and string routines only (memcpy, memcmp, memset): no
/// wait lives there. Windows' VCRUNTIME140.dll and VCRUNTIME140_1.dll; not ucrtbase.dll, nor
/// Linux's libc, which hold the waits as well.
fn is_memory_routines(module: &str) -> bool {
    module.to_ascii_lowercase().starts_with("vcruntime")
}

/// A function a thread waits in: the system's waits and sleeps, locks, I/O.
fn is_wait(function: &str) -> bool {
    const WAITS: &[&str] = &[
        "Wait",
        "wait",
        "Sleep",
        "sleep",
        "Delay",
        "futex",
        "psynch",
        "poll",
        "select",
        "Recv",
        "recv",
        "NtRead",
        "IoCompletion",
        "accept",
        "semaphore",
        "park",
        "lock_slow",
        "syscall",
        "mach_msg",
    ];
    WAITS.iter().any(|w| function.contains(w))
}

/// Where a panic begins on its thread's stack (core::panicking::panic_fmt and the like): what is
/// above it is the panic hook and the reporter asking for the dump. Not the last such frame:
/// every stack ends in start-up's std::panicking::catch_unwind. 0 when none is found.
fn panic_entry(frames: &[Frame]) -> usize {
    frames
        .iter()
        .position(|f| {
            f.function.as_deref().map(trim_function).is_some_and(|n| {
                n.starts_with("core::panicking")
                    || n.starts_with("std::panicking::begin_panic")
                    || n.contains("rust_begin_unwind")
            })
        })
        .unwrap_or(0)
}

/// The thread a report is about: the window thread for a freeze, else the one the dump was
/// taken for.
fn key_thread<'a>(kind: Kind, input: &Input<'a>) -> Option<&'a Thread> {
    let a = input.analysis?;
    if kind == Kind::Freeze {
        let f = input.notes.freeze.as_ref()?;
        return a
            .thread(f.ui_thread)
            .filter(|_| f.ui_thread != 0)
            .or_else(|| f.main.then(|| a.threads.first()).flatten());
    }
    a.thread(a.requesting?)
}

/// A freeze whose window thread was already back in the event loop's wait when the dump was taken:
/// a frame in progress never has that on its stack, so the frame had ended. The dump follows the
/// watchdog's request, and came 7 s after it on a stalled computer (#355). winit's wait, on Windows;
/// other systems' stacks keep the verdicts below.
fn over_before_snapshot(kind: Kind, input: &Input) -> bool {
    kind == Kind::Freeze
        && input.notes.freeze.is_some()
        && key_thread(kind, input).is_some_and(|t| {
            t.frames.iter().any(|f| {
                f.function
                    .as_deref()
                    .is_some_and(|n| n.contains("wait_for_messages"))
            })
        })
}

/// The first frame in the program's own code, past the system, Rust's standard library, locks,
/// panics and the crash reporter itself: a function of the program's own crates first (named as
/// its main module, the dump's first: "dannexdownloadmanager", or DDM's `mdm_*` crates), else
/// of any crate linked into it (egui, winit…).
fn first_own_frame(frames: &[Frame], main_module: Option<&str>) -> Option<String> {
    let own_crate = main_module
        .map(|m| m.split('.').next().unwrap_or(m).replace('-', "_"))
        .unwrap_or_else(|| "dannexdownloadmanager".to_owned());
    let paths: Vec<String> = frames
        .iter()
        .filter(|f| main_module.is_none_or(|m| f.module.as_deref() == Some(m)))
        .filter_map(|f| f.function.as_deref())
        .map(trim_function)
        .filter(|p| is_code(p))
        .collect();
    let crate_of = |p: &str| p.split("::").next().unwrap_or("").to_owned();
    // DDM's window procedures only pass the system's messages on to winit: every frame drawn
    // has one below it (2.2.0's freeze inside a graphics driver was filed under one).
    let passes_on = |p: &str| {
        let last = p.rsplit("::").next().unwrap_or(p);
        last.ends_with("_proc") || last == "main"
    };
    paths
        .iter()
        .find(|p| {
            let c = crate_of(p);
            (c == own_crate || (c.starts_with("mdm_") && c != "mdm_crash")) && !passes_on(p)
        })
        .or_else(|| paths.first())
        .cloned()
}

/// A Rust function path outside the machinery (not a C symbol, not std, locks or panics).
fn is_code(path: &str) -> bool {
    let machinery = [
        "std::",
        "core::",
        "alloc::",
        "parking_lot",
        "lock_api",
        "mdm_crash::",
        "crash_handler",
        "minidumper",
        "backtrace",
        "__rust",
        "rust_begin",
        "rust_panic",
    ];
    path.contains("::") && !machinery.iter().any(|m| path.starts_with(m))
}

/// A function name without its generic arguments and closure numbers, so the same place reads
/// the same in every build.
fn trim_function(f: &str) -> String {
    // Its parameters too ("crashy::frozen(std::sync::Mutex<…>*)": Windows' symbols carry them).
    let f = f.split('(').next().unwrap_or(f);
    let f = f.trim_start_matches(['<', '&']);
    let mut out = String::new();
    let mut depth = 0;
    for c in f.chars() {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split("::{{closure}}")
        .next()
        .unwrap_or(&out)
        .trim_end_matches("::")
        .to_owned()
}

fn strip_column(location: &str) -> String {
    // "src/a.rs:12:5" → "src/a.rs:12"
    match location.rsplit_once(':') {
        Some((head, col)) if col.chars().all(|c| c.is_ascii_digit()) && head.contains(':') => {
            head.to_owned()
        }
        _ => location.to_owned(),
    }
}

fn thread_title(t: &Thread) -> String {
    match &t.name {
        Some(n) => format!("{n} ({})", t.id),
        None => t.id.to_string(),
    }
}

fn write_frames(s: &mut String, frames: &[Frame], max: usize) {
    for (i, f) in frames.iter().take(max).enumerate() {
        let module = f.module.as_deref().unwrap_or("?");
        match &f.function {
            Some(func) => {
                let _ = write!(s, "{i:>3}: {func}");
                if let Some(file) = &f.file {
                    let _ = write!(
                        s,
                        "\n       at {}:{}",
                        short_path(file),
                        f.line.unwrap_or(0)
                    );
                }
                let _ = writeln!(s);
            }
            None => {
                let _ = writeln!(s, "{i:>3}: {module} + {:#x}", f.offset);
            }
        }
    }
    if frames.len() > max {
        let _ = writeln!(s, "     … {} more", frames.len() - max);
    }
}

/// A source path from where it means something: `crates/app/src/winui.rs` rather than the build
/// machine's checkout, `library/std/src/…` for the standard library, a crate's own path under
/// the cargo registry.
fn short_path(p: &str) -> String {
    let p = p.replace('\\', "/");
    for mark in ["/crates/", "/library/", "/registry/src/", "/git/checkouts/"] {
        if let Some(i) = p.find(mark) {
            return p[i + 1..].to_owned();
        }
    }
    p
}

fn duration(secs: u64) -> String {
    match secs {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min {} s", s / 60, s % 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

/// The home folder as `~` (in paths of either kind of separator).
pub fn scrub(text: &str, home: Option<&Path>) -> String {
    let Some(home) = home.map(|h| h.display().to_string()) else {
        return text.to_owned();
    };
    if home.len() < 3 {
        return text.to_owned();
    }
    let mut out = text.replace(&home, "~");
    let flipped = home.replace('\\', "/");
    if flipped != home {
        out = out.replace(&flipped, "~");
    }
    out
}

#[cfg(test)]
mod tests;
