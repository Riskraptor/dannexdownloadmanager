//! The cloud services' synced folders on this computer: a file put there is uploaded by the
//! service's own app (OneDrive, Google Drive for desktop, Dropbox, iCloud Drive), which DDM
//! never talks to. Found where each app keeps its folder on each system: Windows' OneDrive
//! variables, Google Drive's drive (its `.shortcut-targets-by-id` folder) or mirrored folder,
//! Dropbox's own `info.json`, iCloud for Windows' folder; macOS's `~/Library/CloudStorage` and
//! iCloud Drive's `Mobile Documents`; on Linux the folders their clients make. Looked for off
//! the window's thread (a network drive can be slow to answer).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    OneDrive,
    /// OneDrive for work or school (a company's).
    OneDriveWork,
    GoogleDrive,
    Dropbox,
    ICloud,
}

impl Service {
    #[cfg(test)]
    pub const ALL: [Service; 5] = [
        Service::OneDrive,
        Service::OneDriveWork,
        Service::GoogleDrive,
        Service::Dropbox,
        Service::ICloud,
    ];

    /// Its name, as its maker writes it (the menus' label).
    pub fn name(self) -> &'static str {
        match self {
            Service::OneDrive => "OneDrive",
            // i18n: Send to: the OneDrive of a company or school (Microsoft's name for it); keep "OneDrive"
            Service::OneDriveWork => crate::i18n::mark("OneDrive for work or school"),
            Service::GoogleDrive => "Google Drive",
            Service::Dropbox => "Dropbox",
            Service::ICloud => "iCloud Drive",
        }
    }
}

/// A service's folder found here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub service: Service,
    pub dir: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    Mac,
    Linux,
}

/// Where to look (the system's, or a test's stand-in).
pub struct Env {
    pub os: Os,
    pub home: Option<PathBuf>,
    /// The environment's variables (`OneDrive`, `APPDATA`…).
    pub vars: Vec<(String, String)>,
    /// Windows' drives, for Google Drive's own (`G:\`).
    pub drives: Vec<PathBuf>,
}

impl Env {
    /// This computer's.
    pub fn system() -> Env {
        let os = if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        };
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .filter(|h| h.is_absolute());
        let vars = std::env::vars().collect();
        let drives = if os == Os::Windows {
            (b'D'..=b'Z')
                .map(|c| PathBuf::from(format!("{}:\\", c as char)))
                .collect()
        } else {
            Vec::new()
        };
        Env {
            os,
            home,
            vars,
            drives,
        }
    }

    fn var(&self, name: &str) -> Option<PathBuf> {
        self.vars
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| PathBuf::from(v))
            .filter(|p| p.is_absolute())
    }

    fn home(&self, rel: &str) -> Option<PathBuf> {
        self.home.as_ref().map(|h| h.join(rel))
    }
}

/// The services' folders found with `env`, one per service, in [`Service::ALL`]'s order.
pub fn find(env: &Env) -> Vec<Place> {
    let mut found: Vec<Place> = Vec::new();
    let mut add = |service: Service, dir: Option<PathBuf>| {
        if let Some(dir) = dir.filter(|d| d.is_dir())
            && !found.iter().any(|p| p.service == service || p.dir == dir)
        {
            found.push(Place { service, dir });
        }
    };
    match env.os {
        Os::Windows => {
            add(Service::OneDrive, env.var("OneDriveConsumer"));
            add(Service::OneDriveWork, env.var("OneDriveCommercial"));
            add(Service::OneDrive, env.var("OneDrive"));
            add(Service::OneDrive, env.home("OneDrive"));
            for d in &env.drives {
                add(Service::GoogleDrive, google_drive_root(d));
            }
            add(Service::GoogleDrive, env.home("My Drive"));
            add(Service::GoogleDrive, env.home("Google Drive/My Drive"));
            add(Service::GoogleDrive, env.home("Google Drive"));
            for base in [env.var("APPDATA"), env.var("LOCALAPPDATA")] {
                add(
                    Service::Dropbox,
                    base.and_then(|b| dropbox_info(&b.join("Dropbox").join("info.json"))),
                );
            }
            add(Service::Dropbox, env.home("Dropbox"));
            add(Service::ICloud, env.home("iCloudDrive"));
            add(Service::ICloud, env.home("iCloud Drive"));
        }
        Os::Mac => {
            if let Some(storage) = env.home("Library/CloudStorage") {
                for name in sub_dirs(&storage) {
                    let dir = storage.join(&name);
                    if name == "OneDrive-Personal" {
                        add(Service::OneDrive, Some(dir));
                    } else if name.starts_with("OneDrive-") {
                        add(Service::OneDriveWork, Some(dir));
                    } else if name.starts_with("GoogleDrive-") {
                        add(Service::GoogleDrive, my_drive(&dir));
                    } else if name == "Dropbox" || name.starts_with("Dropbox-") {
                        add(Service::Dropbox, Some(dir));
                    }
                }
            }
            add(
                Service::ICloud,
                env.home("Library/Mobile Documents/com~apple~CloudDocs"),
            );
            add(
                Service::Dropbox,
                env.home(".dropbox/info.json")
                    .and_then(|f| dropbox_info(&f)),
            );
            add(Service::Dropbox, env.home("Dropbox"));
            add(Service::GoogleDrive, env.home("Google Drive"));
            add(Service::OneDrive, env.home("OneDrive"));
        }
        Os::Linux => {
            add(
                Service::Dropbox,
                env.home(".dropbox/info.json")
                    .and_then(|f| dropbox_info(&f)),
            );
            add(Service::Dropbox, env.home("Dropbox"));
            add(Service::OneDrive, env.home("OneDrive"));
            for name in ["Google Drive", "GoogleDrive", "google-drive", "gdrive"] {
                add(Service::GoogleDrive, env.home(name));
            }
        }
    }
    found.sort_by_key(|p| p.service);
    found
}

/// The folders found, looked for again in the background at most every 30 s (the menu asks at
/// every frame it is open; the answer is the last one found).
#[derive(Default)]
pub struct Finder {
    found: std::sync::Arc<std::sync::Mutex<Vec<Place>>>,
    looked: std::sync::Mutex<Option<std::time::Instant>>,
}

impl Finder {
    pub fn places(&self) -> Vec<Place> {
        let mut looked = self.looked.lock().unwrap();
        if looked.is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(30)) {
            *looked = Some(std::time::Instant::now());
            let slot = self.found.clone();
            crate::launch::spawn("cloud-places", move || {
                let found = find(&Env::system());
                *slot.lock().unwrap() = found;
            });
        }
        self.found.lock().unwrap().clone()
    }
}

/// The folders in `dir` (not hidden ones).
fn sub_dirs(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.') && !n.starts_with('$'))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Google Drive for desktop's own drive (`G:\`): its "My Drive", where files go.
fn google_drive_root(drive: &Path) -> Option<PathBuf> {
    if !drive.join(".shortcut-targets-by-id").is_dir() && !drive.join("My Drive").is_dir() {
        return None;
    }
    my_drive(drive)
}

/// In a Google Drive account's folder: "My Drive", or the one folder in its place (its name
/// is translated) besides the shared drives and other computers.
fn my_drive(account: &Path) -> Option<PathBuf> {
    let mine = account.join("My Drive");
    if mine.is_dir() {
        return Some(mine);
    }
    let others = ["Shared drives", "Other computers"];
    let rest: Vec<String> = sub_dirs(account)
        .into_iter()
        .filter(|n| !others.contains(&n.as_str()))
        .collect();
    match rest.as_slice() {
        [only] => Some(account.join(only)),
        _ => None,
    }
}

/// Dropbox's folder, from its `info.json` (the personal account's, else the business one's).
fn dropbox_info(file: &Path) -> Option<PathBuf> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    ["personal", "business"]
        .iter()
        .find_map(|k| v.get(k)?.get("path")?.as_str().map(PathBuf::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs(root: &Path, rels: &[&str]) {
        for r in rels {
            std::fs::create_dir_all(root.join(r)).unwrap();
        }
    }

    fn env(os: Os, home: &Path, vars: Vec<(&str, PathBuf)>, drives: Vec<PathBuf>) -> Env {
        Env {
            os,
            home: Some(home.to_owned()),
            vars: vars
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_string_lossy().into_owned()))
                .collect(),
            drives,
        }
    }

    #[test]
    fn windows() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("Users/ana");
        dirs(
            &home,
            &[
                "OneDrive",
                "OneDrive - Contoso",
                "iCloudDrive",
                "AppData/Roaming/Dropbox",
            ],
        );
        // Dropbox elsewhere than the usual place, said in its info.json.
        let dropbox = t.path().join("D/Dropbox (Personal)");
        // Made as it is: "x/." isn't made with its missing parents on Linux.
        std::fs::create_dir_all(&dropbox).unwrap();
        std::fs::write(
            home.join("AppData/Roaming/Dropbox/info.json"),
            serde_json::json!({ "personal": { "path": dropbox } }).to_string(),
        )
        .unwrap();
        // Google Drive for desktop's own drive, in German ("Meine Ablage").
        let g = t.path().join("G");
        dirs(
            &g,
            &[".shortcut-targets-by-id", "Meine Ablage", "$RECYCLE.BIN"],
        );
        let e = env(
            Os::Windows,
            &home,
            vec![
                ("OneDrive", home.join("OneDrive")),
                ("OneDriveConsumer", home.join("OneDrive")),
                ("OneDriveCommercial", home.join("OneDrive - Contoso")),
                ("APPDATA", home.join("AppData/Roaming")),
            ],
            vec![t.path().join("E"), g.clone()],
        );
        let found = find(&e);
        assert_eq!(
            found,
            [
                Place {
                    service: Service::OneDrive,
                    dir: home.join("OneDrive")
                },
                Place {
                    service: Service::OneDriveWork,
                    dir: home.join("OneDrive - Contoso")
                },
                Place {
                    service: Service::GoogleDrive,
                    dir: g.join("Meine Ablage")
                },
                Place {
                    service: Service::Dropbox,
                    dir: dropbox
                },
                Place {
                    service: Service::ICloud,
                    dir: home.join("iCloudDrive")
                },
            ]
        );
        // Nothing installed: nothing found.
        let bare = t.path().join("Users/bob");
        dirs(&bare, &["Documents"]);
        assert!(find(&env(Os::Windows, &bare, Vec::new(), Vec::new())).is_empty());
    }

    #[test]
    fn macos() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("Users/ana");
        dirs(
            &home,
            &[
                "Library/CloudStorage/OneDrive-Personal",
                "Library/CloudStorage/OneDrive-Contoso",
                "Library/CloudStorage/GoogleDrive-ana@example.com/My Drive",
                "Library/CloudStorage/GoogleDrive-ana@example.com/Shared drives",
                "Library/CloudStorage/Dropbox",
                "Library/Mobile Documents/com~apple~CloudDocs",
            ],
        );
        let found = find(&env(Os::Mac, &home, Vec::new(), Vec::new()));
        let services: Vec<Service> = found.iter().map(|p| p.service).collect();
        assert_eq!(services, Service::ALL);
        assert!(found[2].dir.ends_with("My Drive"));
        assert!(found[4].dir.ends_with("com~apple~CloudDocs"));
    }

    #[test]
    fn linux() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home/ana");
        dirs(&home, &["Dropbox", "OneDrive", "Google Drive", ".dropbox"]);
        let found = find(&env(Os::Linux, &home, Vec::new(), Vec::new()));
        let services: Vec<Service> = found.iter().map(|p| p.service).collect();
        assert_eq!(
            services,
            [Service::OneDrive, Service::GoogleDrive, Service::Dropbox]
        );
    }
}
