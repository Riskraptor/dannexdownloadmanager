# DDM's changes to egui_glow

This is egui_glow 0.37.0 from `github.com/Riskraptor/egui` at 0904bd1 (the commit DDM's other egui
crates come from), copied here so that Dannex Download Manager can mend it without another commit of
that whole repository. The change carries a `DDM` comment. It is egui's code under its own licences
(`LICENSE-MIT`, `LICENSE-APACHE`), outside DDM's workspace and its lints, built as the dependency it
was.

- **No texture from the driver is a frame without its new pictures, not the end of the app**
  (`src/painter.rs`). On a Mac whose screens have just changed (a monitor plugged in, the lid
  closed), OpenGL can make no texture for a moment. That was an `unwrap`. Such textures stay in the
  list they came in, for the next frame; eframe (`vendor/eframe`) sees them there and paints again.
