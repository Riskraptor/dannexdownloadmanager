//! Linux and macOS counterparts of what `win32` does through Windows (macOS's build experimental):
//! starting with the session, the browsers' host registration, sounds, showing a file in its
//! folder, the torrent link handler and the rest. Most run the system's own tool, so they need no
//! library; the exceptions are the desktop's look, notifications, the tray host, the keychain,
//! power and the connection's cost on Linux (D-Bus through zbus, the settings daemon's XSETTINGS
//! through x11rb), Finder's file icons and the keychain on macOS (AppKit, security-framework), and
//! the crash reports: signals and Mach exceptions through crash-handler, thread and process ids
//! through libc.
//!
//! Its parts are the modules below, each named for what it asks of the system (`startup`,
//! `shell`, `power`…), as `win32`'s are; the rest of the app calls them as `unix::…`, through the
//! re-exports here. Only this module tree may use `unsafe`, allowed item by item.

mod adapters;
mod browser_host;
mod browsers;
mod busy;
mod dock;
mod ed2k_assoc;
mod files;
mod hotkey;
mod icons;
mod keychain;
mod look;
mod memory;
mod netcost;
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod open_events;
mod own_windows;
mod player;
mod power;
mod process;
mod proxy;
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod reopen;
mod screens;
mod session;
mod shell;
mod startup;
mod system;
#[cfg(target_os = "linux")]
mod theme_settings;
// macOS asks Launch Services instead (`open_events`).
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod torrent_assoc;
mod tray;
mod wifi;
#[cfg(target_os = "linux")]
mod window_system;

pub use self::adapters::*;
pub use self::browser_host::*;
pub use self::browsers::*;
pub use self::busy::*;
pub use self::dock::*;
pub use self::ed2k_assoc::*;
pub use self::files::*;
pub use self::hotkey::Hotkey;
pub use self::icons::*;
pub use self::keychain::*;
pub use self::look::*;
pub use self::memory::*;
pub use self::netcost::*;
#[cfg(target_os = "macos")]
pub use self::open_events::receive_opened;
pub use self::own_windows::*;
pub use self::player::*;
pub use self::power::*;
pub use self::process::*;
pub use self::proxy::*;
#[cfg(target_os = "macos")]
pub use self::reopen::*;
pub use self::screens::*;
pub use self::session::*;
pub use self::shell::*;
pub use self::startup::*;
pub use self::system::*;
pub use self::torrent_assoc::*;
pub use self::tray::*;
pub use self::wifi::*;
#[cfg(target_os = "linux")]
pub use self::window_system::*;
