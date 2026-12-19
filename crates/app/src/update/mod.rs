//! Updating in place (Help → Check for updates → Update now, and the window the automatic check
//! opens): this copy's release file fetched and checked in the background (`mdm_tools::update`:
//! DDM's engine, the release's signed checksum list), then put where this copy is on a thread of
//! its own ([`apply`]: by the kind of copy, each program it runs bounded), through the [`Phase`]s
//! of a [`Job`] whose every wait has a bound and whose end the window says in plain words
//! ([`Failure`]). Cancel stops it until the new files start going in ([`Phase::cancellable`]);
//! from there it finishes, or puts every old file back. DDM closes for it and the new copy
//! takes over ([`restart`]). An update the power going cut off half-way is put back at the next
//! start ([`cut`]).

mod apply;
mod cut;
mod installed;
mod job;
mod rate;
mod restart;

#[cfg(windows)]
pub use installed::Entry;
pub use job::Job;
pub use rate::Rate;
pub use restart::*;

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use mdm_tools::update::Install;

/// The switch the updated copy starts with.
pub const UPDATED: &str = "/updated";

/// Tries of a download the network cut off (each resumes where the last stopped) before the
/// update says the connection is the trouble.
pub const DOWNLOAD_TRIES: u32 = mdm_tools::update::TRIES;
/// The longest a program the update runs (`tar`, `hdiutil`, `ditto`) may take.
pub const TOOL_LIMIT: Duration = Duration::from_secs(180);
/// The longest the system's password prompt and what runs after it (a package tool) may take.
pub const ADMIN_LIMIT: Duration = Duration::from_secs(15 * 60);
/// Once the new copy is starting, the old one is gone within this, whatever holds it.
pub const EXIT_GRACE: Duration = Duration::from_secs(30);
/// How long the new copy waits for the old one to be gone: longer than [`EXIT_GRACE`].
pub const LOCK_WAIT: Duration = Duration::from_secs(45);

/// What follows once the file is in place.
#[derive(Debug)]
pub enum Next {
    /// DDM closes once this has started: the new copy (or the setup, which starts it).
    /// Started by the window when it takes the result, so an update cancelled meanwhile starts
    /// nothing. Boxed: a Command is some 200 bytes, the other variant none.
    Restart(Box<Command>),
    /// Handed to the system's package installer (a .deb or .rpm): DDM stays open.
    Opened,
}

/// Where an update is, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The signed checksum list, then the release file (the engine checks it as it ends).
    Downloading,
    /// The download was cut off: waiting a moment before trying again ([`Job::attempt`]).
    Retrying,
    /// Unpacking the new files beside the old ones, nothing changed yet.
    Preparing,
    /// The system asks for the administrator's password, then installs.
    Authorizing,
    /// The new files go in place: it finishes, or puts the old ones back.
    Replacing,
}

impl Phase {
    /// Whether Cancel (or closing the window) still stops the update: until anything changes.
    pub fn cancellable(self) -> bool {
        matches!(
            self,
            Phase::Downloading | Phase::Retrying | Phase::Preparing
        )
    }
}

/// The steps the update window shows: what a person follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Download,
    Check,
    Install,
    Restart,
}

impl Step {
    pub const ALL: [Step; 4] = [Step::Download, Step::Check, Step::Install, Step::Restart];

    /// The step `phase` is in; a download that has all its bytes is being checked (the engine
    /// checks its SHA-256 against the signed list as it ends).
    pub fn of(phase: Phase, downloaded: bool) -> Step {
        match phase {
            Phase::Downloading | Phase::Retrying if downloaded => Step::Check,
            Phase::Downloading | Phase::Retrying => Step::Download,
            Phase::Preparing | Phase::Authorizing | Phase::Replacing => Step::Install,
        }
    }
}

/// Why an update didn't happen, as the window words it (help/marks.rs).
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// No connection, or it kept dropping (after [`DOWNLOAD_TRIES`]); the detail.
    Offline(String),
    /// The server answered with an error (the file gone, GitHub busy); the detail.
    Server(String),
    /// Not enough room on the disk: bytes needed and free, when known.
    NoSpace {
        needed: Option<u64>,
        free: Option<u64>,
    },
    /// The disk refused (another reason than room); the detail.
    Disk(String),
    /// The file doesn't match the release's signed checksum list, or the list isn't signed
    /// by DDM's key.
    NotGenuine,
    /// The release lacks something (its file for this copy, the program in it); what.
    Incomplete(String),
    /// This user may not change DDM's folder, and the system can't ask for the administrator.
    NoAccess(PathBuf),
    /// Another program kept a file open past the wait; nothing was changed.
    InUse(PathBuf),
    /// The password prompt was closed.
    Declined,
    /// A program the update ran failed (the package tool, the swap run as the administrator).
    ToolFailed(String),
    /// A step went past its bound.
    TooSlow,
    /// The swap couldn't put this file back: the folder has old and new files.
    Broken(PathBuf),
    /// After the restart, the version that came back isn't the new one: told by [`Pending`].
    NotInstalled { to: String },
    /// Cancelled (not an error the window shows).
    Cancelled,
    /// Anything else; the detail.
    Other(String),
}

impl Failure {
    /// mdm-tools' error as a failure the window words.
    pub fn from_tools(e: &mdm_tools::Error) -> Failure {
        use mdm_engine::Error as Engine;
        use mdm_tools::Error as E;
        match e {
            E::Http(h) if h.status().is_some() => Failure::Server(crate::errors::tools(e)),
            E::Http(_) | E::Adapter(_) => Failure::Offline(crate::errors::tools(e)),
            E::Io(io) => io_failure(io, crate::errors::tools(e)),
            E::BadSignature | E::BadChecksum => Failure::NotGenuine,
            E::Missing(what) | E::BadRelease(what) => Failure::Incomplete(what.clone()),
            E::InUse(p) => Failure::InUse(p.clone()),
            E::NoAccess(p) => Failure::NoAccess(p.clone()),
            E::Broken(p) => Failure::Broken(p.clone()),
            E::Download(Engine::Cancelled) => Failure::Cancelled,
            E::Download(Engine::NoSpace { needed, free }) => Failure::NoSpace {
                needed: Some(*needed),
                free: Some(*free),
            },
            E::Download(Engine::DiskFull) => Failure::NoSpace {
                needed: None,
                free: None,
            },
            E::Download(Engine::ChecksumMismatch(_)) => Failure::NotGenuine,
            E::Download(Engine::Io(io)) => io_failure(io, crate::errors::tools(e)),
            E::Download(Engine::DestinationUnavailable(_) | Engine::DriveGone) => {
                Failure::Disk(crate::errors::tools(e))
            }
            E::Download(Engine::Status(_) | Engine::Throttled(..)) => {
                Failure::Server(crate::errors::tools(e))
            }
            E::Download(Engine::Adapter(_)) => Failure::Offline(crate::errors::tools(e)),
            E::Download(d) if d.network_lost() => Failure::Offline(crate::errors::tools(e)),
            _ => Failure::Other(crate::errors::tools(e)),
        }
    }

    /// Whether the window offers Try again (a cancelled update is no failure; a broken folder
    /// needs the release's own download).
    pub fn can_retry(&self) -> bool {
        !matches!(self, Failure::Cancelled | Failure::Broken(_))
    }
}

/// A disk error as a failure: no room, no permission, else the disk's own words (`detail`).
fn io_failure(io: &std::io::Error, detail: String) -> Failure {
    match io.kind() {
        std::io::ErrorKind::StorageFull => Failure::NoSpace {
            needed: None,
            free: None,
        },
        _ => Failure::Disk(detail),
    }
}

/// The release file this copy updates from, when `assets` (name, address) has it (by either of
/// its names, [`Install::assets`]) and the signature of the release's checksum list.
pub fn asset_for(install: Install, version: &str, assets: &[(String, String)]) -> Option<String> {
    let has = |n: &str| assets.iter().any(|(a, _)| a == n);
    if !(has("SHA256SUMS.txt") && has("SHA256SUMS.txt.sig")) {
        return None;
    }
    install.assets(version).into_iter().find(|n| has(n))
}

/// Where update files are kept: until a version as new as theirs runs ([`tidy`]).
fn folder() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("updates"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_signed_release_with_this_copys_file_updates_it() {
        let a = |names: &[&str]| -> Vec<(String, String)> {
            names
                .iter()
                .map(|n| (n.to_string(), format!("https://x/{n}")))
                .collect()
        };
        let full = a(&[
            "DannexDownloadManager-0.2.2-setup.exe",
            "SHA256SUMS.txt",
            "SHA256SUMS.txt.sig",
        ]);
        assert_eq!(
            asset_for(Install::Installer, "0.2.2", &full).as_deref(),
            Some("DannexDownloadManager-0.2.2-setup.exe")
        );
        // An unsigned release, another kind's file, a build from source: no.
        let unsigned = a(&["DannexDownloadManager-0.2.2-setup.exe", "SHA256SUMS.txt"]);
        assert_eq!(asset_for(Install::Installer, "0.2.2", &unsigned), None);
        assert_eq!(asset_for(Install::PortableZip, "0.2.2", &full), None);
        assert_eq!(asset_for(Install::Source, "0.2.2", &full), None);
    }

    /// Linux's and macOS's files lose "-experimental" in a release: a copy finds its file by
    /// either name, the plain one first.
    #[test]
    fn a_release_names_linux_files_either_way() {
        let release = |names: &[&str]| -> Vec<(String, String)> {
            names
                .iter()
                .chain(&["SHA256SUMS.txt", "SHA256SUMS.txt.sig"])
                .map(|n| (n.to_string(), format!("https://x/{n}")))
                .collect()
        };
        let old = "DannexDownloadManager-0.3.0-linux-x86_64-experimental.AppImage";
        let new = "DannexDownloadManager-0.3.0-linux-x86_64.AppImage";
        let deb = "DannexDownloadManager-0.3.0-linux-x86_64.deb";
        for (assets, want) in [
            (release(&[old]), Some(old)),
            (release(&[new, deb]), Some(new)),
            (release(&[old, new]), Some(new)),
            (release(&[deb]), None),
        ] {
            assert_eq!(
                asset_for(Install::AppImage, "0.3.0", &assets).as_deref(),
                want,
                "{assets:?}"
            );
        }
        assert_eq!(
            asset_for(Install::Deb, "0.3.0", &release(&[new, deb])).as_deref(),
            Some(deb)
        );
        // Unsigned: neither.
        let unsigned = vec![(new.to_string(), format!("https://x/{new}"))];
        assert_eq!(asset_for(Install::AppImage, "0.3.0", &unsigned), None);
    }

    #[test]
    fn the_steps_follow_the_phases() {
        assert_eq!(Step::of(Phase::Downloading, false), Step::Download);
        assert_eq!(Step::of(Phase::Retrying, false), Step::Download);
        // All the bytes in: the engine checks them against the signed list.
        assert_eq!(Step::of(Phase::Downloading, true), Step::Check);
        for phase in [Phase::Preparing, Phase::Authorizing, Phase::Replacing] {
            assert_eq!(Step::of(phase, true), Step::Install);
        }
        assert!(Step::ALL.windows(2).all(|w| w[0] < w[1]));
    }

    /// mdm-tools' errors land on the failures the window words: no room, not genuine, the
    /// network, a held file, a folder that can't be changed.
    #[test]
    fn errors_become_plain_failures() {
        use mdm_engine::Error as Engine;
        use mdm_tools::Error as E;
        let f = |e: E| Failure::from_tools(&e);
        assert_eq!(f(E::BadSignature), Failure::NotGenuine);
        assert_eq!(f(E::BadChecksum), Failure::NotGenuine);
        assert_eq!(
            f(E::Download(Engine::NoSpace {
                needed: 10,
                free: 5
            })),
            Failure::NoSpace {
                needed: Some(10),
                free: Some(5)
            }
        );
        assert_eq!(
            f(E::Download(Engine::DiskFull)),
            Failure::NoSpace {
                needed: None,
                free: None
            }
        );
        assert_eq!(
            f(E::Io(std::io::ErrorKind::StorageFull.into())),
            Failure::NoSpace {
                needed: None,
                free: None
            }
        );
        assert_eq!(f(E::Download(Engine::Cancelled)), Failure::Cancelled);
        assert!(matches!(
            f(E::Download(Engine::Net {
                kind: mdm_engine::NetKind::Lost,
                cause: "x".into()
            })),
            Failure::Offline(_)
        ));
        assert!(matches!(
            f(E::Download(Engine::Status(reqwest::StatusCode::NOT_FOUND))),
            Failure::Server(_)
        ));
        assert_eq!(f(E::InUse("a".into())), Failure::InUse("a".into()));
        assert_eq!(f(E::NoAccess("b".into())), Failure::NoAccess("b".into()));
        assert_eq!(f(E::Broken("c".into())), Failure::Broken("c".into()));
        assert_eq!(
            f(E::Missing("SHA256SUMS.txt".into())),
            Failure::Incomplete("SHA256SUMS.txt".into())
        );
        assert!(!Failure::Broken("c".into()).can_retry());
        assert!(Failure::InUse("a".into()).can_retry());
    }
}
