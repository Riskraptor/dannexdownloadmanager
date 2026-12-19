//! The system's file and folder choosers, opened beside the window and answered later.

/// A system file or folder dialog's answer, from its thread.
type Slot<T> = std::sync::Arc<std::sync::Mutex<Option<Option<T>>>>;
pub(super) type PickSlot = Slot<std::path::PathBuf>;

/// Show a system Open / Save / folder dialog (`ask` builds and runs it) on a thread of its
/// own: it blocked the app's windows while open (progress windows stood still). One per
/// `key` at a time; [`picked`] gives its answer on a later frame.
pub fn start_pick(
    ctx: &egui::Context,
    key: &str,
    ask: impl FnOnce() -> Option<std::path::PathBuf> + Send + 'static,
) {
    start_pick_for(ctx, key, ask);
}

/// [`start_pick`] with what `ask` made of the path chosen (a file read or written, a folder
/// tried), still on the dialog's thread: the disk may take seconds to answer. [`picked_for`]
/// gives it.
pub fn start_pick_for<T: Send + 'static>(
    ctx: &egui::Context,
    key: &str,
    ask: impl FnOnce() -> Option<T> + Send + 'static,
) {
    let id = egui::Id::unique(("pick", key));
    if ctx.data(|d| d.get_temp::<Slot<T>>(id)).is_some() {
        return;
    }
    let slot: Slot<T> = Default::default();
    ctx.data_mut(|d| d.insert_temp(id, slot.clone()));
    let wake = ctx.clone();
    let (theirs, woken) = (slot.clone(), ctx.clone());
    // Started beside the window's thread (#11).
    crate::launch::spawn_else(
        "pick",
        move || {
            let answer = ask();
            *slot.lock().unwrap() = Some(answer);
            wake.request_repaint();
        },
        // No thread for it (the system out of memory): as if cancelled, so it can be asked
        // again.
        move || {
            *theirs.lock().unwrap() = Some(None);
            woken.request_repaint();
        },
    );
}

/// Whether [`start_pick`]'s dialog `key` is still waiting for its answer to be taken: open, or
/// answered and not yet read by [`picked`].
pub fn picking(ctx: &egui::Context, key: &str) -> bool {
    let id = egui::Id::unique(("pick", key));
    ctx.data(|d| d.get_temp::<PickSlot>(id)).is_some()
}

/// The path chosen in [`start_pick`]'s dialog `key`, once (None while it is open, or when it
/// was cancelled).
pub fn picked(ctx: &egui::Context, key: &str) -> Option<std::path::PathBuf> {
    picked_for(ctx, key)
}

/// What [`start_pick_for`]'s dialog `key` came to, once, as [`picked`].
pub fn picked_for<T: Send + 'static>(ctx: &egui::Context, key: &str) -> Option<T> {
    let id = egui::Id::unique(("pick", key));
    let slot = ctx.data(|d| d.get_temp::<Slot<T>>(id))?;
    let answer = slot.lock().unwrap().take()?;
    ctx.data_mut(|d| d.remove::<Slot<T>>(id));
    answer
}
