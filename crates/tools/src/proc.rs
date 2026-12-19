//! Supervised helper processes (yt-dlp, gallery-dl): every child ends with all it started when it
//! is stopped and when DDM ends, even on a crash (a Windows Job Object; a process group of its
//! own elsewhere, `group`), runs without a console window in a folder it can write (`place`),
//! gets its arguments in fixed layers (the user's extras, ours, then the fixed ones and `--` before the
//! URL) with CR / LF / NUL refused, keeps only a short stderr tail for messages, and goes through
//! the chosen network adapter (#35, `crate::relay`).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod browser;
mod child;
mod command;
mod cookies;
mod environment;
#[cfg(unix)]
mod group;
mod lookup;
mod network;
mod place;
mod reading;
mod roots;
#[cfg(test)]
mod tests;
mod youtube;

pub use self::browser::*;
pub use self::child::*;
pub use self::command::*;
pub use self::cookies::*;
pub(crate) use self::environment::has_js_runtime;
pub use self::lookup::*;
pub use self::network::*;
pub use self::place::absolute;
pub use self::reading::*;
pub use self::youtube::*;

// What only the parts share (each takes it, and this module's imports, with `use super::*`).
use self::environment::*;

#[derive(Debug, thiserror::Error)]
pub enum ProcError {
    #[error("an argument contains a line break or NUL")]
    BadArgument,
    #[error("could not start {0}: {1}")]
    Start(String, std::io::Error),
    #[error("{0} took too long and was stopped")]
    Timeout(String),
    /// Its run was no longer wanted and was ended (`output_until`'s `stop`).
    #[error("{0} was stopped: it was no longer needed")]
    Stopped(String),
    #[error("{tool} failed: {message}")]
    Failed { tool: String, message: String },
    /// The chosen network adapter is down, or yt-dlp can't be held to it here (#35).
    #[error(transparent)]
    Adapter(#[from] mdm_engine::NetError),
}
