//! Files a paired phone sends this computer (the remote control's uploads, crates/remote
//! uploads.rs): where each goes, as Options → Remote says (the device's own folder, else the
//! chosen one, a folder per phone, or the download folder sorted into category folders as a
//! download is; a folder sent as a folder kept as it is under it), that folder checked before
//! each file (there, writable, room), and whether to ask first (a very large file, a nearly full
//! drive); and the finished file in the list as a finished download "From <phone>", told in the
//! tray, its window saying where it is (app/phone_transfers.rs). A folder that can't take it
//! never stops a transfer: the file goes to the download folder and DDM says why and what to do.

use super::*;

/// Where files from phones go, for one device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// The download folder, in the category folder of the file's type.
    Categories,
    /// One folder.
    Folder(PathBuf),
    /// Asked each time the file came (it waits in the download folder meanwhile).
    Ask,
    /// The download folder, in a folder of the phone's name.
    PerPhone,
}

/// The Files from phones choices' values: by category (""), ask each time, a folder per phone,
/// a folder.
pub(crate) const ASK: &str = "ask";
pub(crate) const PER_PHONE: &str = "per-phone";

/// The choice for `device` (its id): its own folder, else the one for every phone.
pub(crate) fn place_for(settings: &Settings, device: &str) -> Place {
    let chosen = settings
        .phone_folders
        .get(device)
        .filter(|f| !f.trim().is_empty())
        .unwrap_or(&settings.phone_files);
    match chosen.trim() {
        "" => Place::Categories,
        ASK => Place::Ask,
        PER_PHONE => Place::PerPhone,
        f => Place::Folder(PathBuf::from(f)),
    }
}

/// Whether `dir` takes files now: it is there (or can be made) and a file can be written in it.
pub(crate) fn writable(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let probe = dir.join(format!(".ddm-write-{}", std::process::id()));
    std::fs::write(&probe, b"").map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

impl App {
    /// Where a paired device's file goes (`Command::upload`): its path (under the folder it
    /// came in, for a folder sent as a folder), numbered when the name is taken, the free space
    /// there, and whether to ask first.
    pub(super) fn upload_place(&mut self, ask: &ipc::phone::UploadAsk) -> String {
        let name = mdm_remote::uploads::clean_name(&ask.name);
        let folder = ask
            .folder
            .as_deref()
            .and_then(mdm_remote::uploads::clean_folder);
        let by_type = || {
            let cat = Category::of(&name);
            self.settings.category_dir(cat, &self.downloads)
        };
        let dir = match place_for(&self.settings, &ask.device_id) {
            Place::Folder(f) => match writable(&f) {
                Ok(()) => f,
                Err(e) => {
                    // Never stuck: the download folder meanwhile, and the person told.
                    self.notice = Some((
                        // i18n: title of the message when the folder chosen for files from phones can't take them
                        crate::i18n::mark("Files from phones"),
                        crate::i18n::fmt(
                            // i18n: the folder chosen for files from phones can't be written; {folder} = it, {error} = why; "Options → Remote" names DDM's own page
                            crate::i18n::t(
                                "Files from phones can't go to {folder} ({error}): they go to the download folder meanwhile. Choose another folder in Options → Remote, or the default.",
                            ),
                            &[("folder", &f.to_string_lossy()), ("error", &e)],
                        ),
                    ));
                    by_type()
                }
            },
            Place::PerPhone => {
                let own = mdm_remote::uploads::clean_name(&ask.device);
                self.downloads.join(own)
            }
            Place::Categories | Place::Ask => by_type(),
        };
        // A folder sent as a folder: kept as it is, under where its files go.
        let dir = match &folder {
            Some(f) => f.split('/').fold(dir, |d, part| d.join(part)),
            None => dir,
        };
        let _ = writable(&dir);
        let path = mdm_engine::naming::destination(&dir, &name);
        let free = mdm_engine::disk::volume_of(&dir).map(|v| v.free);
        // A very large file, or a nearly full drive: the person says first (Options).
        let confirm = (!ask.approved && self.settings.phone_ask_big)
            .then(|| crate::phones::confirm_for(ask.size, free))
            .flatten()
            .map(str::to_owned);
        ipc::api::line(&ipc::phone::UploadPlace {
            path: path.to_string_lossy().into_owned(),
            free,
            confirm,
        })
    }

    /// A paired device's file came whole (`Command::upload_done`): a finished download in the
    /// list "From <phone>", a notice, and the folder asked for when Options says so.
    pub(super) fn upload_landed(&mut self, done: &ipc::phone::UploadDone) -> String {
        let dest = PathBuf::from(&done.path);
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let url = url::Url::from_file_path(&dest)
            .unwrap_or_else(|_| url::Url::parse("file:///").expect("a file address"));
        let from = crate::i18n::fmt(
            // i18n: the Description of a file a paired phone sent this computer; {device} = the phone's name
            crate::i18n::t("From {device}"),
            &[("device", &done.device)],
        );
        let category = Category::of(&name);
        let id = self.push_item(
            url,
            dest.clone(),
            category,
            from,
            Some(done.size),
            None,
            ipc::Command::default(),
            "from a paired phone",
        );
        if let Some(i) = self.item(id) {
            i.file_name = name.clone();
            i.status = Status::Complete;
            i.downloaded = done.size;
        }
        self.dirty = true;
        let title = crate::i18n::fmt(
            // i18n: a notification's title when a paired phone sent a file; {device} = the phone's name
            crate::i18n::t("{device} sent you a file"),
            &[("device", &done.device)],
        );
        tracing::info!("notification: a file from a paired phone");
        self.phone_notify(&title, &name);
        // Ask each time: where to keep it, now (it is in the download folder meanwhile); else
        // its window says where it is, with Open, Show in folder and Change folder....
        if place_for(&self.settings, &done.device_id) == Place::Ask {
            self.phone_file_asks.push(id);
        } else {
            self.phone_landed_window(&dest);
        }
        "ok".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each choice, and a device's own folder before it.
    #[test]
    fn where_files_from_phones_go() {
        let mut s = Settings::default();
        assert_eq!(place_for(&s, "phone"), Place::Categories, "the default");
        s.phone_files = "ask".into();
        assert_eq!(place_for(&s, "phone"), Place::Ask);
        s.phone_files = PER_PHONE.into();
        assert_eq!(place_for(&s, "phone"), Place::PerPhone);
        s.phone_files = "D:\\Phone".into();
        assert_eq!(place_for(&s, "phone"), Place::Folder("D:\\Phone".into()));
        s.phone_folders.insert("tablet".into(), "E:\\Tablet".into());
        assert_eq!(place_for(&s, "tablet"), Place::Folder("E:\\Tablet".into()));
        assert_eq!(place_for(&s, "phone"), Place::Folder("D:\\Phone".into()));
        s.phone_folders.insert("tablet".into(), String::new());
        assert_eq!(
            place_for(&s, "tablet"),
            Place::Folder("D:\\Phone".into()),
            "empty: the default"
        );
    }

    /// A folder that is there takes files; a file where the folder should be doesn't.
    #[test]
    fn folders_are_checked() {
        let dir = tempfile::tempdir().unwrap();
        assert!(writable(&dir.path().join("new")).is_ok(), "made");
        let file = dir.path().join("a-file");
        std::fs::write(&file, b"x").unwrap();
        assert!(writable(&file).is_err());
        assert!(writable(&file.join("under")).is_err());
    }
}
