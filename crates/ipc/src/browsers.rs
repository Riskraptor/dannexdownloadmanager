//! The browsers the extension runs in, and where each reads native messaging host manifests:
//! one table for the native host (which writes the manifests), and the app (which lists the
//! browsers and checks the manifests are there), #41.
//!
//! Sources: each browser's own code or packaging (Chromium's `launch_context_win.cc` and
//! `chrome_paths*.cc`, Firefox's `nsXREDirProvider.cpp`, Helium's
//! `scan-chrome-native-messaging-hosts.patch` and branding patches, Zen's issue #10622, Brave's
//! `brave_main_delegate.cc`, `chrome_paths_linux.cc` and `chromium_install_modes.h`); folders
//! marked "unverified" in issue #41 come from other projects' installers and cost nothing when
//! absent.
//!
//! Everyone's folders on Linux (`LINUX_SYSTEM_HOST_DIRS`), which the .deb and .rpm ship a manifest
//! in (#266), each browser's documented one: Chrome's and Chromium's from Chrome's "Native
//! messaging" guide (developer.chrome.com/docs/extensions/develop/concepts/native-messaging,
//! "Native messaging host location") and `chrome_paths.cc` (`DIR_NATIVE_MESSAGING`: Chrome's
//! branding reads `/etc/opt/chrome`, every other build `/etc/chromium`); Edge's from Microsoft's
//! (learn.microsoft.com/microsoft-edge/extensions/developer-guide/native-messaging, Linux);
//! Brave's from `brave_main_delegate.cc` (Linux: Chrome's, `/etc/opt/chrome`); Vivaldi, built
//! without Chrome's branding, reads Chromium's (as Vivaldi's forum confirms); Firefox's from
//! MDN's "Native manifests" (Linux, global: `/usr/lib/mozilla` or `/usr/lib64/mozilla`); Helium
//! reads Chromium's, then Chrome's (its patch, above). Opera, Thorium and Firefox's forks
//! document none: they keep their manifest in the home folder.

use std::path::{Path, PathBuf};

/// Which manifest a browser reads: Chromium's (`allowed_origins`) or Firefox's
/// (`allowed_extensions`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Chromium,
    Gecko,
}

/// A browser DDM knows by name.
#[derive(Debug)]
pub struct Browser {
    /// Its name in the app (the offer window, Options).
    pub name: &'static str,
    pub family: Family,
    /// macOS: its app bundles, in /Applications or ~/Applications.
    pub mac_apps: &'static [&'static str],
    /// Linux: its commands on the PATH.
    pub linux_cmds: &'static [&'static str],
    /// macOS: its data folders under ~/Library/Application Support. A Chromium browser reads
    /// `<folder>/NativeMessagingHosts`; for a Gecko one the folder only says it is there.
    pub mac_data: &'static [&'static str],
    /// Linux: the same, under $XDG_CONFIG_HOME (~/.config).
    pub linux_config: &'static [&'static str],
    /// Linux: Gecko data folders under $HOME (`.zen`).
    pub linux_home: &'static [&'static str],
    /// Linux: the folders for everyone it reads host manifests from as well, after its user
    /// folder (`LINUX_SYSTEM_HOST_DIRS`); none known for some.
    pub linux_system: &'static [&'static str],
    /// macOS: the folder under ~/Library/Application Support whose `NativeMessagingHosts` a
    /// Chromium browser reads when it isn't its own data folder (Brave reads Chrome's).
    pub mac_hosts: Option<&'static str>,
    /// It offers the extensions named in its data folders' `External Extensions` (Chromium's
    /// DIR_USER_EXTERNAL_EXTENSIONS, read for one user) at its next start: on Linux (Chromium's
    /// branding only, not Chrome's) and on macOS ([`external_dirs`]).
    pub linux_user_external: bool,
    pub mac_user_external: bool,
    /// The store's update service as it names it there.
    pub store_update_url: &'static str,
}

const fn chromium(
    name: &'static str,
    mac_apps: &'static [&'static str],
    linux_cmds: &'static [&'static str],
    mac_data: &'static [&'static str],
    linux_config: &'static [&'static str],
) -> Browser {
    Browser {
        name,
        family: Family::Chromium,
        mac_apps,
        linux_cmds,
        mac_data,
        linux_config,
        linux_home: &[],
        linux_system: &[],
        mac_hosts: None,
        linux_user_external: false,
        mac_user_external: false,
        store_update_url: crate::extension::STORE_UPDATE_URL,
    }
}

impl Browser {
    /// On macOS it reads host manifests from `folder`'s `NativeMessagingHosts`, not its own.
    const fn mac_hosts_in(mut self, folder: &'static str) -> Browser {
        self.mac_hosts = Some(folder);
        self
    }

    /// On Linux it reads the manifests for everyone in `folders` too.
    const fn linux_system_in(mut self, folders: &'static [&'static str]) -> Browser {
        self.linux_system = folders;
        self
    }

    /// It reads `External Extensions` in its data folders, for one user, on Linux and macOS.
    const fn user_external(mut self, linux: bool, mac: bool) -> Browser {
        self.linux_user_external = linux;
        self.mac_user_external = mac;
        self
    }

    /// It names the store's update service `url` (Helium).
    const fn store_update_url(mut self, url: &'static str) -> Browser {
        self.store_update_url = url;
        self
    }
}

/// Linux: Chrome's folder for everyone (Google's builds of Chrome, every channel; Brave).
const ETC_CHROME: &str = "/etc/opt/chrome/native-messaging-hosts";
/// Linux: Chromium's (every build without Chrome's branding that keeps Chromium's: Vivaldi).
const ETC_CHROMIUM: &str = "/etc/chromium/native-messaging-hosts";
/// Linux: Edge's.
const ETC_EDGE: &str = "/etc/opt/edge/native-messaging-hosts";
/// Linux: Firefox's, `lib64`'s on 64-bit Fedora and openSUSE (MDN, "Native manifests").
const MOZILLA: [&str; 2] = [
    "/usr/lib/mozilla/native-messaging-hosts",
    "/usr/lib64/mozilla/native-messaging-hosts",
];

/// Linux: every folder for everyone a browser reads host manifests from, with the family whose
/// manifest goes there: where the .deb and .rpm put theirs (`dannexdownloadmanager-nmhost
/// --package-manifests`), and `--register --all-users` too.
pub const LINUX_SYSTEM_HOST_DIRS: &[(&str, Family)] = &[
    (ETC_CHROME, Family::Chromium),
    (ETC_CHROMIUM, Family::Chromium),
    (ETC_EDGE, Family::Chromium),
    (MOZILLA[0], Family::Gecko),
    (MOZILLA[1], Family::Gecko),
];

const fn gecko(
    name: &'static str,
    mac_apps: &'static [&'static str],
    linux_cmds: &'static [&'static str],
    mac_data: &'static [&'static str],
    linux_config: &'static [&'static str],
    linux_home: &'static [&'static str],
) -> Browser {
    Browser {
        name,
        family: Family::Gecko,
        mac_apps,
        linux_cmds,
        mac_data,
        linux_config,
        linux_home,
        linux_system: &[],
        mac_hosts: None,
        linux_user_external: false,
        mac_user_external: false,
        store_update_url: crate::extension::STORE_UPDATE_URL,
    }
}

/// Every browser DDM names, Chromium's first.
pub const BROWSERS: &[Browser] = &[
    // Each channel keeps its own folder (Chromium's chrome_paths_linux.cc and chrome_paths_mac.mm).
    chromium(
        "Google Chrome",
        &[
            "Google Chrome.app",
            "Google Chrome Beta.app",
            "Google Chrome Dev.app",
            "Google Chrome Canary.app",
        ],
        &[
            "google-chrome",
            "google-chrome-stable",
            "google-chrome-beta",
            "google-chrome-unstable",
            "google-chrome-canary",
        ],
        &[
            "Google/Chrome",
            "Google/Chrome Beta",
            "Google/Chrome Dev",
            "Google/Chrome Canary",
        ],
        &[
            "google-chrome",
            "google-chrome-beta",
            "google-chrome-unstable",
            "google-chrome-canary",
        ],
    )
    .linux_system_in(&[ETC_CHROME])
    .user_external(false, true),
    chromium(
        "Chromium",
        &["Chromium.app"],
        &["chromium", "chromium-browser"],
        &["Chromium"],
        &["chromium"],
    )
    .linux_system_in(&[ETC_CHROMIUM]),
    chromium(
        "Microsoft Edge",
        &[
            "Microsoft Edge.app",
            "Microsoft Edge Beta.app",
            "Microsoft Edge Dev.app",
            "Microsoft Edge Canary.app",
        ],
        &[
            "microsoft-edge",
            "microsoft-edge-stable",
            "microsoft-edge-beta",
            "microsoft-edge-dev",
        ],
        &[
            "Microsoft Edge",
            "Microsoft Edge Beta",
            "Microsoft Edge Dev",
            "Microsoft Edge Canary",
        ],
        &[
            "microsoft-edge",
            "microsoft-edge-beta",
            "microsoft-edge-dev",
        ],
    )
    .linux_system_in(&[ETC_EDGE]),
    // Brave and Brave Origin (#253), each channel in its own folder (`-Beta`, `-Dev`, `-Nightly`),
    // all named "Brave" to the extension. On Linux each reads its own folder; on macOS all read
    // Chrome's (brave_main_delegate.cc); on Windows, Chromium's and Chrome's keys.
    chromium(
        "Brave",
        &[
            "Brave Browser.app",
            "Brave Browser Beta.app",
            "Brave Browser Nightly.app",
            "Brave Origin.app",
            "Brave Origin Beta.app",
            "Brave Origin Nightly.app",
        ],
        &[
            "brave-browser",
            "brave",
            "brave-browser-beta",
            "brave-browser-nightly",
            "brave-origin",
            "brave-origin-beta",
            "brave-origin-nightly",
        ],
        &[
            "BraveSoftware/Brave-Browser",
            "BraveSoftware/Brave-Browser-Beta",
            "BraveSoftware/Brave-Browser-Nightly",
            "BraveSoftware/Brave-Origin",
            "BraveSoftware/Brave-Origin-Beta",
            "BraveSoftware/Brave-Origin-Nightly",
        ],
        &[
            "BraveSoftware/Brave-Browser",
            "BraveSoftware/Brave-Browser-Beta",
            "BraveSoftware/Brave-Browser-Dev",
            "BraveSoftware/Brave-Browser-Nightly",
            "BraveSoftware/Brave-Origin",
            "BraveSoftware/Brave-Origin-Beta",
            "BraveSoftware/Brave-Origin-Dev",
            "BraveSoftware/Brave-Origin-Nightly",
        ],
    )
    .mac_hosts_in("Google/Chrome")
    .linux_system_in(&[ETC_CHROME]),
    chromium(
        "Vivaldi",
        &["Vivaldi.app"],
        &["vivaldi", "vivaldi-stable", "vivaldi-snapshot"],
        &["Vivaldi"],
        &["vivaldi", "vivaldi-snapshot"],
    )
    .linux_system_in(&[ETC_CHROMIUM]),
    // Opera's folders: unverified.
    chromium(
        "Opera",
        &["Opera.app"],
        &["opera"],
        &["com.operasoftware.Opera"],
        &["opera"],
    ),
    // Helium reads its own folder, then Chrome's (on Linux and macOS); `.dev` is an unofficial
    // build's. On Linux, built with Chromium's branding, it then reads Chromium's folder for
    // everyone, then Chrome's (its scan-chrome-native-messaging-hosts.patch; both paths are in
    // its program, #685), so the .deb's and .rpm's manifest covers it. On Windows it reads
    // Chromium's key, then Chrome's (launch_context_win.cc), as Chromium does. It offers the
    // extensions named in its own folder's `External Extensions` on Linux and macOS, through its
    // services when they name the store by its own address; Chrome's entries (the registry's on
    // Windows) name Google's, which answers it "no update", so it offers nothing from them (#685).
    chromium(
        "Helium",
        &["Helium.app"],
        &["helium", "helium-browser"],
        &["net.imput.helium"],
        &["net.imput.helium", "net.imput.helium.dev"],
    )
    .linux_system_in(&[ETC_CHROMIUM, ETC_CHROME])
    .user_external(true, true)
    .store_update_url(crate::extension::HELIUM_STORE_UPDATE_URL),
    // Thorium's and Arc's folders: unverified.
    chromium(
        "Thorium",
        &["Thorium.app"],
        &["thorium-browser"],
        &["Thorium"],
        &["thorium"],
    ),
    chromium("Arc", &["Arc.app"], &[], &["Arc/User Data"], &[]),
    gecko(
        "Mozilla Firefox",
        &["Firefox.app"],
        &["firefox"],
        &["Mozilla", "Firefox"],
        &["mozilla"],
        // The Snap (Ubuntu's own Firefox) keeps its profile in its snap folder and never makes
        // ~/.mozilla; it reaches the host through the desktop portal, which reads ~/.mozilla's,
        // then Mozilla's folders for everyone (xdg-desktop-portal's WebExtensions portal).
        &[".mozilla", "snap/firefox/common/.mozilla"],
    )
    .linux_system_in(&MOZILLA),
    gecko(
        "Zen Browser",
        &["Zen.app", "Zen Browser.app"],
        &["zen", "zen-browser", "zen-bin"],
        &["Zen"],
        &["zen"],
        &[".zen"],
    ),
    gecko(
        "LibreWolf",
        &["LibreWolf.app"],
        &["librewolf"],
        &["LibreWolf"],
        &[],
        &[".librewolf"],
    ),
    // Floorp's and Waterfox's: unverified (no patch found; they read Firefox's folder).
    gecko(
        "Floorp",
        &["Floorp.app"],
        &["floorp"],
        &["Floorp"],
        &[],
        &[".floorp"],
    ),
    gecko(
        "Waterfox",
        &["Waterfox.app"],
        &["waterfox"],
        &["Waterfox"],
        &[],
        &[".waterfox"],
    ),
];

/// The browser named `name` in the table.
pub fn named(name: &str) -> Option<&'static Browser> {
    BROWSERS.iter().find(|b| b.name == name)
}

/// Windows: the programs of the browsers in the table, with the folder that tells apart those
/// that share a program's name (Chrome, Chromium and Helium all install a `chrome.exe`).
pub const WINDOWS_PROGRAMS: &[(&str, Option<&str>, &str)] = &[
    ("chrome.exe", Some(r"\google\chrome\"), "Google Chrome"),
    ("chrome.exe", Some(r"\imput\helium\"), "Helium"),
    ("chrome.exe", Some(r"\chromium\"), "Chromium"),
    ("msedge.exe", None, "Microsoft Edge"),
    ("brave.exe", None, "Brave"),
    ("vivaldi.exe", None, "Vivaldi"),
    ("opera.exe", None, "Opera"),
    ("thorium.exe", None, "Thorium"),
    ("firefox.exe", None, "Mozilla Firefox"),
    ("zen.exe", None, "Zen Browser"),
    ("librewolf.exe", None, "LibreWolf"),
    ("floorp.exe", None, "Floorp"),
    ("waterfox.exe", None, "Waterfox"),
];

/// Windows: the browser `program` (a full path) is, by its file name and folder; none for a
/// program not in the table (or a `chrome.exe` in another folder).
pub fn windows_named(program: &str) -> Option<&'static str> {
    let lower = program.to_lowercase();
    let file = lower.rsplit(['\\', '/']).next().unwrap_or(&lower);
    WINDOWS_PROGRAMS
        .iter()
        .find(|(exe, folder, _)| *exe == file && folder.is_none_or(|f| lower.contains(f)))
        .map(|(_, _, name)| *name)
}

/// Windows: the program a `shell\open\command` value starts (`"C:\…\zen.exe" -osint -url "%1"`
/// or unquoted `C:\…\x.exe %1`).
pub fn command_program(command: &str) -> Option<String> {
    let c = command.trim();
    let program = if let Some(rest) = c.strip_prefix('"') {
        rest.split('"').next()?
    } else {
        let end = c.to_lowercase().find(".exe").map(|i| i + 4)?;
        &c[..end]
    };
    let program = program.trim();
    (!program.is_empty()).then(|| program.to_owned())
}

/// Windows lists Internet Explorer as a browser; it can't run the extension.
pub fn windows_can_run_extension(program: &str) -> bool {
    !program.to_lowercase().ends_with("iexplore.exe")
}

/// The host manifest's file name, in every folder.
pub const HOST_MANIFEST: &str = "com.dannexdownloadmanager.host.json";

/// Linux and macOS (`mac`): the folders to write the host manifest into, each with the family
/// whose manifest goes there, for this user (`home`, `config` = $XDG_CONFIG_HOME) or for
/// everyone. A user's folder is given only for a browser that is there.
///
/// Firefox and its forks (Zen, LibreWolf, Floorp, Waterfox) all read Mozilla's own user folder,
/// `~/.mozilla/native-messaging-hosts` or `~/Library/Application Support/Mozilla/
/// NativeMessagingHosts`, even when they keep their data elsewhere (Firefox's newer
/// `~/.config/mozilla`, Zen's `~/.zen`, the Snap's `~/snap/firefox`): it is given, to be created,
/// when any of them is there.
///
/// `host` (Linux, for one user): the helper being registered. A browser that already reads a
/// manifest for everyone naming it (the .deb's or .rpm's, #266) gets no user folder: the package
/// manager removes that one with the package, and nothing is left in the home folder. Mozilla's
/// user folder is given while one Gecko browser there doesn't read such a manifest.
pub fn host_dirs(
    home: &Path,
    config: &Path,
    mac: bool,
    all_users: bool,
    host: Option<&Path>,
) -> Vec<(PathBuf, Family)> {
    host_dirs_in(Path::new("/"), home, config, mac, all_users, host)
}

/// `host_dirs`, with everyone's folders under `root` (`/`; a test's own folder).
fn host_dirs_in(
    root: &Path,
    home: &Path,
    config: &Path,
    mac: bool,
    all_users: bool,
    host: Option<&Path>,
) -> Vec<(PathBuf, Family)> {
    let system = |d: &str| root.join(d.trim_start_matches('/'));
    let mut dirs: Vec<(PathBuf, Family)> = Vec::new();
    if all_users {
        if mac {
            dirs.extend(
                [
                    "/Library/Google/Chrome/NativeMessagingHosts",
                    "/Library/Application Support/Chromium/NativeMessagingHosts",
                    "/Library/Microsoft/Edge/NativeMessagingHosts",
                ]
                .iter()
                .map(|d| (system(d), Family::Chromium)),
            );
            dirs.push((
                system("/Library/Application Support/Mozilla/NativeMessagingHosts"),
                Family::Gecko,
            ));
        } else {
            dirs.extend(LINUX_SYSTEM_HOST_DIRS.iter().map(|(d, f)| (system(d), *f)));
        }
        // Everyone's: only where the browser's folder is.
        dirs.retain(|(d, _)| d.parent().is_some_and(Path::is_dir));
        return dirs;
    }
    // A browser that reads a manifest for everyone naming this helper.
    let covered = |b: &Browser| {
        !mac && host.is_some_and(|host| {
            b.linux_system
                .iter()
                .any(|d| names_program(&system(d).join(HOST_MANIFEST), host))
        })
    };
    let support = home.join("Library/Application Support");
    let data = |b: &Browser| -> Vec<PathBuf> {
        if mac {
            b.mac_data.iter().map(|d| support.join(d)).collect()
        } else {
            b.linux_config
                .iter()
                .map(|d| config.join(d))
                .chain(b.linux_home.iter().map(|d| home.join(d)))
                .collect()
        }
    };
    let mut push = |d: PathBuf, f: Family| {
        if !dirs.iter().any(|(x, _)| *x == d) {
            dirs.push((d, f));
        }
    };
    let mut gecko_there = false;
    for b in BROWSERS {
        let there: Vec<PathBuf> = data(b).into_iter().filter(|d| d.is_dir()).collect();
        if there.is_empty() || covered(b) {
            continue;
        }
        match (b.family, b.mac_hosts.filter(|_| mac)) {
            // Brave on macOS: Chrome's folder, made if need be, whichever channel is there.
            (Family::Chromium, Some(hosts)) => {
                push(
                    support.join(hosts).join("NativeMessagingHosts"),
                    Family::Chromium,
                );
            }
            (Family::Chromium, None) => {
                for d in there {
                    push(d.join("NativeMessagingHosts"), Family::Chromium);
                }
            }
            (Family::Gecko, _) => gecko_there = true,
        }
    }
    if gecko_there {
        if mac {
            push(support.join("Mozilla/NativeMessagingHosts"), Family::Gecko);
            // LibreWolf reads its own first.
            if support.join("LibreWolf").is_dir() {
                push(
                    support.join("LibreWolf/NativeMessagingHosts"),
                    Family::Gecko,
                );
            }
        } else {
            push(home.join(".mozilla/native-messaging-hosts"), Family::Gecko);
            if home.join(".librewolf").is_dir() {
                push(
                    home.join(".librewolf/native-messaging-hosts"),
                    Family::Gecko,
                );
            }
        }
    }
    dirs
}

/// A browser's folder of external extensions in its data folder (Chromium's
/// DIR_USER_EXTERNAL_EXTENSIONS).
const USER_EXTERNAL: &str = "External Extensions";

/// Linux and macOS: the folders whose `<id>.json`, naming the store's update service as the
/// browser reading it names it (the second of each pair), makes it offer that extension at its
/// next start ("New extension added", the user turning it on there), for this user (`home`,
/// `config` = $XDG_CONFIG_HOME) or for everyone, each given only where its browser is.
///
/// For one user, each browser marked so reads `External Extensions` in its data folder: Chrome on
/// macOS, Helium on both, by its own name for the store (#685); Chrome on Linux reads none in the
/// home folder. For everyone, Chrome's: on macOS `/Library/Application Support/Google/Chrome/
/// External Extensions` (chrome_paths.cc, DIR_EXTERNAL_EXTENSIONS), on Linux
/// `/usr/share/google-chrome/extensions`. Helium reads macOS's too, and an entry there, read
/// before its own, would win with Google's address: none is written there for it. Windows offers
/// the extension through the registry (crates/nmhost).
pub fn external_dirs(
    home: &Path,
    config: &Path,
    mac: bool,
    all_users: bool,
) -> Vec<(PathBuf, &'static str)> {
    external_dirs_in(Path::new("/"), home, config, mac, all_users)
}

/// `external_dirs`, with everyone's folders under `root` (`/`; a test's own folder).
fn external_dirs_in(
    root: &Path,
    home: &Path,
    config: &Path,
    mac: bool,
    all_users: bool,
) -> Vec<(PathBuf, &'static str)> {
    let system = |d: &str| root.join(d.trim_start_matches('/'));
    if all_users {
        // Chrome's folder for everyone, where Chrome is.
        let (dir, chrome) = if mac {
            (
                "/Library/Application Support/Google/Chrome/External Extensions",
                "/Applications/Google Chrome.app",
            )
        } else {
            ("/usr/share/google-chrome/extensions", "/opt/google/chrome")
        };
        return if system(chrome).exists() {
            vec![(system(dir), crate::extension::STORE_UPDATE_URL)]
        } else {
            Vec::new()
        };
    }
    let support = home.join("Library/Application Support");
    let mut dirs: Vec<(PathBuf, &'static str)> = Vec::new();
    for b in BROWSERS {
        let data: Vec<PathBuf> = match mac {
            true if b.mac_user_external => b.mac_data.iter().map(|d| support.join(d)).collect(),
            false if b.linux_user_external => {
                b.linux_config.iter().map(|d| config.join(d)).collect()
            }
            _ => continue,
        };
        for d in data.into_iter().filter(|d| d.is_dir()) {
            let d = d.join(USER_EXTERNAL);
            if !dirs.iter().any(|(x, _)| *x == d) {
                dirs.push((d, b.store_update_url));
            }
        }
    }
    dirs
}

/// Whether the host manifest at `manifest` starts `program` (the same file), and it runs.
pub fn names_program(manifest: &Path, program: &Path) -> bool {
    let Some(named) = manifest_program(manifest) else {
        return false;
    };
    let same = match (
        std::fs::canonicalize(&named),
        std::fs::canonicalize(program),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    same && runs(&named)
}

/// A program file that can be run.
fn runs(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    // Windows reads its manifests through the registry, not these folders.
    #[cfg(not(unix))]
    meta.is_file()
}

/// The program the host manifest at `manifest` starts (its `path`; a relative one, which
/// Windows allows, is beside the manifest), when the manifest can be read.
pub fn manifest_program(manifest: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(manifest).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let path = PathBuf::from(json.get("path")?.as_str()?.trim());
    if path.as_os_str().is_empty() {
        return None;
    }
    Some(match manifest.parent() {
        Some(dir) if path.is_relative() => dir.join(path),
        _ => path,
    })
}

#[cfg(test)]
mod tests;
