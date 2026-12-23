//! Options → OK and what follows from the settings: the changes acted on, the events' sounds and
//! the virus checks of finished downloads.

use super::*;

/// Options → Sounds' events, in their order there (`Settings::sounds`), as the log names them.
pub(super) const SOUND_EVENTS: [&str; 4] = [
    "download complete",
    "download failed",
    "queue started",
    "queue stopped",
];

impl App {
    /// Options → OK: keep the new settings and act on what changed.
    pub(super) fn apply_options(&mut self, mut new: Settings) {
        // Convert and send's choices aren't Options': kept as they are now (crate::after).
        new.after = std::mem::take(&mut self.settings.after);
        new.publish_categories();
        if !new.archive_passwords_keep {
            new.archive_passwords.clear();
        }
        // Portable mode writes nothing outside its folder (the option is off there).
        if new.launch_on_startup != self.settings.launch_on_startup
            && mdm_ipc::portable_dir().is_none()
        {
            #[cfg(windows)]
            crate::win32::set_run_at_startup(new.launch_on_startup);
            #[cfg(unix)]
            crate::unix::set_run_at_startup(new.launch_on_startup);
        }
        // Test browser integration → Let Chrome and Edge offer the extension by themselves.
        if new.extension_offers != self.settings.extension_offers {
            crate::extension::offer(new.extension_offers);
        }
        // Options → eD2k → Open eD2k links with DDM: ticked, the person asks DDM to open them
        // (Windows' Default apps where another app was chosen there); unticked, what points at
        // DDM goes. Off the window's thread: the system's settings are written.
        if new.ed2k_associations != self.settings.ed2k_associations {
            if new.ed2k_associations {
                crate::launch::blocking(&self.rt, || {
                    tracing::info!("ed2k association: {:?}", crate::assoc::offer_ed2k());
                });
            } else {
                crate::launch::blocking(&self.rt, crate::assoc::release_ed2k);
            }
        }
        self.settings = new;
        self.nets.stale();
        // The network adapter, the proxy and the DNS first: what is applied below, and what the
        // rest of this frame starts, goes as they say.
        let ctx = self.ui_ctx.clone();
        self.share_network(&ctx);
        // The eD2k client running takes the servers and the upload limit at once (the port and
        // incoming connections, its next start).
        self.ed2k_host.apply(&self.settings);
        crate::regional::set(&self.settings.regional);
        // Options → Remote: listening started, stopped or moved.
        if let Some(r) = &self.remote {
            crate::remote::apply(r, &self.settings);
        }
        // aria2 programs: started, stopped or moved.
        self.aria2
            .apply(crate::remote::aria2_config(&self.settings));
        // LAN Boost: on, off, or found another way (the listener moved).
        if let Some(l) = &self.lan {
            crate::lan::apply(l, &self.settings);
        }
        if self.settings.proxy_mode == 2 {
            crate::pacfetch::refresh(&self.settings.proxy_script, &self.rt);
        }
        self.apply_speed_limit();
        self.dirty = true;
    }

    /// The settings as the list saves them: a run without a window's own values replaced by the
    /// list's (crate::headless::Overrides); else as they are.
    pub(super) fn settings_to_save(&self) -> std::borrow::Cow<'_, Settings> {
        match &self.headless_kept {
            Some(kept) => {
                let mut s = self.settings.clone();
                kept.restore(&mut s);
                std::borrow::Cow::Owned(s)
            }
            None => std::borrow::Cow::Borrowed(&self.settings),
        }
    }

    /// Options → Sounds: play the sound for event `i` (complete, failed, queue started,
    /// queue stopped/finished) when it is on.
    pub(super) fn sound(&self, i: usize) {
        event_sound(&self.settings, i);
    }

    /// Options → Downloads → Virus checking settings: finished download `id`'s file, when it is
    /// one of the types listed, goes to the antivirus program beside the window (viruscheck.rs);
    /// its answer comes in `poll_virus_checks`. A torrent's or a gallery's folder isn't a file.
    pub(super) fn virus_check(&mut self, id: u64) {
        // Its mark, content and hash too (app/safety.rs), whatever the antivirus settings.
        self.safety_finished(id);
        let Some(i) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        let applies = |p: &std::path::Path| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            crate::viruscheck::applies(&self.settings, &name)
        };
        // Files out of a ZIP: their folder, when one of them is of a type that is checked.
        let checked = match (&i.zip, &i.written_files) {
            (Some(_), Some(files)) => files.iter().any(|f| applies(f)),
            _ => applies(&i.dest),
        };
        if i.status != Status::Complete || i.torrent.is_some() || i.gallery.is_some() || !checked {
            return;
        }
        crate::viruscheck::start(
            id,
            i.dest.clone(),
            self.settings.virus_program.clone(),
            self.settings.virus_args.clone(),
            self.virus.0.clone(),
            self.ui_ctx.clone(),
        );
    }

    /// The virus checks' answers: in the download's log, and a problem in its Download complete
    /// window, or in a message when that window isn't open.
    pub(super) fn poll_virus_checks(&mut self) {
        self.poll_safety();
        while let Ok(done) = self.virus.1.try_recv() {
            let text = crate::viruscheck::text(&done.verdict, &done.program);
            let Some(item) = self.item(done.id) else {
                continue;
            };
            item.note(text.clone());
            let name = item.file_name.clone();
            self.dirty = true;
            if done.verdict == crate::viruscheck::Verdict::Clean {
                continue;
            }
            if !self.finished_note(done.id, &text) {
                // i18n: title of the message when the antivirus program reported a problem with a finished download
                dialogs::tell(crate::i18n::mark("Virus check"), format!("{name}\n{text}"));
            }
        }
    }
}

/// Options → Sounds: the sound for event `i` (`SOUND_EVENTS`), when it is ticked and has a file.
/// Logged (an off-screen copy plays none: its checks read the line).
pub(super) fn event_sound(settings: &crate::settings::Settings, i: usize) {
    if let Some((true, file)) = settings.sounds.get(i)
        && !file.is_empty()
    {
        tracing::info!("sound: {}", SOUND_EVENTS.get(i).unwrap_or(&"?"));
        crate::options::play_sound(file);
    }
}
