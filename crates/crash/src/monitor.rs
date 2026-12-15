//! The monitor: a second DDM process (`--crash-monitor`) that waits beside the app. When the app
//! crashes, panics or freezes, it asks; the monitor writes the minidump of every thread from
//! outside (a crashed process can't be trusted to do it), and hands the report window an event.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;

use crate::protocol::{Kind, Memory, Notes, SampleDump};

/// What the system's memory is now, and the app's share of it (the system calls live in the
/// app's win32.rs and unix.rs). The monitor asks it when a dump is asked for and when the app
/// ends without a word: a crashed or aborted app can't say it itself.
pub type MemoryProbe = Box<dyn Fn() -> Option<Memory> + Send + Sync>;

/// What the monitor saw, for the report window.
#[derive(Debug)]
pub enum Event {
    /// A dump was written: a crash, a panic or a freeze (the notes say which).
    Dump {
        path: PathBuf,
        kind: Kind,
        notes: Notes,
    },
    /// A dump was asked for but couldn't be written.
    DumpFailed {
        kind: Kind,
        notes: Notes,
        error: String,
    },
    /// The window answers again after a freeze.
    Recovered,
    /// The socket couldn't be opened: the app can never connect, so stop waiting for it.
    ServeFailed(String),
    /// The app is gone: `clean` when it closed normally.
    Gone { clean: bool, notes: Notes },
}

/// The socket the app and its monitor meet on, unique per app process.
pub fn socket_path(app_pid: u32) -> PathBuf {
    std::env::temp_dir().join(format!("ddm-crash-{app_pid}.sock"))
}

/// The folder reports are kept in.
pub fn crashes_dir(data: &Path) -> PathBuf {
    data.join("crashes")
}

/// A new report's file stem: when, and what (`2026-11-01_04-12-09-freeze`).
pub fn stem(kind: Kind) -> String {
    format!(
        "{}-{}",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"),
        kind.word()
    )
}

struct Handler {
    dir: PathBuf,
    notes: Mutex<Notes>,
    events: Mutex<Sender<Event>>,
    memory: MemoryProbe,
}

impl Handler {
    fn send(&self, e: Event) {
        if let Ok(tx) = self.events.lock() {
            let _ = tx.send(e);
        }
    }

    fn notes(&self) -> Notes {
        self.notes.lock().map(|n| n.clone()).unwrap_or_default()
    }

    /// The system's memory noted now (the moment a dump is asked for, or the app ended).
    fn note_memory(&self) {
        let now = (self.memory)();
        if let Ok(mut n) = self.notes.lock() {
            n.memory = now;
        }
    }

    /// The sample kept aside is no longer needed: forgotten, its file removed.
    fn drop_sample(&self) {
        let gone = self.notes.lock().ok().and_then(|mut n| n.sample.take());
        if let Some(s) = gone {
            let _ = std::fs::remove_file(&s.path);
        }
    }

    /// A sample's dump arrived: kept aside in place of the one before (its file removed), for a
    /// freeze whose own dump comes too late (#14). Nothing is reported.
    fn keep_sample(&self, result: Result<minidumper::MinidumpBinary, minidumper::Error>) {
        let older = self.notes.lock().ok().and_then(|mut n| {
            let seconds = n.sample_due.take().unwrap_or(0);
            match result {
                Ok(mut bin) => {
                    use std::io::Write;
                    let _ = bin.file.flush();
                    tracing::info!(
                        "crash monitor: a sample {seconds} s into a long frame, at {}",
                        bin.path.display()
                    );
                    let new = bin.path.clone();
                    n.sample
                        .replace(SampleDump {
                            path: bin.path,
                            seconds,
                        })
                        // Written over by this one (the same second's name): kept.
                        .filter(|old| old.path != new)
                }
                Err(e) => {
                    tracing::warn!("crash monitor: the sample failed: {e:#}");
                    None
                }
            }
        });
        if let Some(s) = older {
            let _ = std::fs::remove_file(&s.path);
        }
    }
}

impl minidumper::ServerHandler for Handler {
    fn create_minidump_file(&self) -> Result<(std::fs::File, PathBuf), std::io::Error> {
        let notes = self.notes();
        let path = if notes.sampling() {
            self.dir.join(format!("{}-sample.dmp", stem(Kind::Freeze)))
        } else {
            self.note_memory();
            self.dir.join(format!("{}.dmp", stem(notes.dump_kind())))
        };
        std::fs::create_dir_all(&self.dir)?;
        let file = std::fs::File::create(&path)?;
        Ok((file, path))
    }

    fn on_minidump_created(
        &self,
        result: Result<minidumper::MinidumpBinary, minidumper::Error>,
    ) -> minidumper::LoopAction {
        if self.notes().sampling() {
            self.keep_sample(result);
            return minidumper::LoopAction::Continue;
        }
        let notes = self.notes();
        let kind = notes.dump_kind();
        if let Ok(mut n) = self.notes.lock() {
            n.dump_done();
        }
        match result {
            Ok(mut bin) => {
                use std::io::Write;
                let _ = bin.file.flush();
                tracing::info!(
                    "crash monitor: {} dump at {}",
                    kind.word(),
                    bin.path.display()
                );
                self.send(Event::Dump {
                    path: bin.path,
                    kind,
                    notes,
                });
            }
            Err(e) => {
                tracing::error!("crash monitor: the dump failed: {e:#}");
                self.send(Event::DumpFailed {
                    kind,
                    notes,
                    error: format!("{e:#}"),
                });
            }
        }
        // A frozen app lives on (it may recover); a crashed one disconnects by itself. A freeze's
        // sample went with its report (its file stays: the report reads it); a crash's isn't
        // read. A later one is new.
        if kind != Kind::Freeze {
            self.drop_sample();
        }
        if let Ok(mut n) = self.notes.lock() {
            n.panic = None;
            n.sample = None;
        }
        minidumper::LoopAction::Continue
    }

    fn on_message(&self, kind: u32, buffer: Vec<u8>) {
        if kind == crate::protocol::kind::SAMPLE_OVER {
            self.drop_sample();
            return;
        }
        let recovered = kind == crate::protocol::kind::RECOVERED;
        if let Ok(mut n) = self.notes.lock() {
            n.take(kind, &buffer);
        }
        if recovered {
            self.send(Event::Recovered);
        }
    }

    fn on_client_disconnected(&self, num_clients: usize) -> minidumper::LoopAction {
        if num_clients == 0 {
            if self.notes().clean {
                // Closed in the middle of a long frame: no freeze to read a sample for.
                self.drop_sample();
            } else {
                self.note_memory();
            }
            let notes = self.notes();
            self.send(Event::Gone {
                clean: notes.clean,
                notes,
            });
            minidumper::LoopAction::Exit
        } else {
            minidumper::LoopAction::Continue
        }
    }
}

/// Serve the app's socket until it disconnects, sending what happens to `events`, the system's
/// memory from `memory` noted with each. Blocks: run it on a thread of its own.
pub fn serve(
    socket: &Path,
    data: &Path,
    events: Sender<Event>,
    memory: MemoryProbe,
) -> Result<(), String> {
    // A socket file left by an earlier run of the same pid would refuse the new one.
    let _ = std::fs::remove_file(socket);
    let mut server = minidumper::Server::with_name(minidumper::SocketName::Path(socket))
        .map_err(|e| e.to_string())?;
    let handler = Handler {
        dir: crashes_dir(data),
        notes: Mutex::new(Notes::default()),
        events: Mutex::new(events),
        memory,
    };
    let shutdown = AtomicBool::new(false);
    let result = server
        .run(Box::new(handler), &shutdown, None)
        .map_err(|e| e.to_string());
    let _ = std::fs::remove_file(socket);
    result
}
