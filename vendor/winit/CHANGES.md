# DDM's changes to winit

This is winit 0.30.13 from `github.com/storytold/winit` at a517b38 (the commit egui's fork is
built on; its own changes are listed in that repository's `PATCHES.md`), copied here so that
Dannex Download Manager can mend it. Its tests, examples and the drawings of its documentation are
left out. The change carries a `DDM` comment. It is winit's code under its Apache-2.0 licence
(`LICENSE`), outside DDM's workspace and its lints, built as the dependency it was.

- **The window lives through the taskbar starting again**
  (`src/platform_impl/windows/event_loop.rs`). When Explorer starts again, each window tells the
  new taskbar whether it has a button there. winit held its lock on the window's state during that
  call; Windows hands the window other messages while the call waits for Explorer, and the first of
  them that needed the same lock hung the window for good. The lock is let go before the call.
