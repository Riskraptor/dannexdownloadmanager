# DDM's changes to eframe

This is eframe 0.37.0 from `github.com/Riskraptor/egui` at 0904bd1 (the commit DDM's other egui
crates come from), copied here so that Dannex Download Manager can mend it without another commit of
that whole repository. Its web part and the features DDM doesn't use are left out. Every change
carries a `DDM` comment. It is egui's code under its own licences (`LICENSE-MIT`, `LICENSE-APACHE`),
outside DDM's workspace and its lints, built as the dependency it was.

- **A window the system doesn't make in time no longer ends the app**
  (`src/native/glow_integration.rs`, `wgpu_integration.rs`, `epi_integration.rs`). A dialog is made
  and run within its parent's pass, and egui needs its answer there. With no window (a busy
  computer, a driver out of memory), eframe returned without running it, and egui panicked. Its UI
  now runs unseen, and the window is tried again 100 ms later.
- **OpenGL that can't change windows for a moment is a frame left out**
  (`src/native/glow_integration.rs`). One OpenGL context goes from window to window; each change had
  two `unwrap`s, and some drivers refuse it now and then (Windows' "os error 1008" from an Intel HD
  Graphics 520). Letting go of the last window may fail (the next one takes over anyway); when the
  next one can't be had, or a frame can't be shown, that frame is left out and painted again 100 ms
  later. A resize that was refused is done with the next frame.
- **Pictures load with whichever window is painted** (both integrations). Each window kept the
  textures of its own passes until it was painted, so the pictures of a dialog stayed blank while
  the main window, whose pass had brought them, was minimized. There is one list now.
- **Hooks for DDM** (`src/native/viewport_hooks.rs`): `window_may_open` (a dialog's window waits
  while the graphics card is busy), `gl_paint_failed` (how many frames in a row a window has
  missed: DDM starts again when it is for good), `swap_waits` (which windows wait for the display,
  on Linux's X11) and `painted` (a window's frame is drawn: a way of drawing that works).
