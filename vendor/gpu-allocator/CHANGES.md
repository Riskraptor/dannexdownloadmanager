# DDM's changes to gpu-allocator

This is gpu-allocator 0.28.0 from crates.io (`github.com/Traverse-Research/gpu-allocator`), which
wgpu takes its Direct3D 12 and Vulkan memory from, copied here so that Dannex Download Manager can
mend it. Its examples are left out. The change carries a `DDM` comment. It is gpu-allocator's code
under its own licences (`LICENSE-MIT`, `LICENSE-APACHE`), outside DDM's workspace and its lints,
built as the dependency it was.

- **Drawing without a graphics card no longer keeps the processor busy** (`src/d3d12/mod.rs`).
  Memory the processor writes for the graphics card was always write-combined: quick to write, and
  some hundred times slower than ordinary memory for the processor to read. Windows' software
  renderer (WARP) is the processor: wgpu's shaders read the number of their sampler from such
  memory at every pixel, and one frame of DDM's window cost about 3 s of processor time. Where the
  card reads through the processor's caches (`CacheCoherentUMA`), the memory is now ordinary
  (write-back), as in Direct3D 12's own upload heaps.
