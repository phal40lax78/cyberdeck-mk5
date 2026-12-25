# Vendored crates

Crates from crates.io, copied unchanged from the registry's extracted
`.crate` and then patched as below. `native/overlay/Cargo.toml` points
at each through `[patch.crates-io]`. To move to a new upstream release:
copy the new version over the folder, re-apply the patch, and bump the
version the `[dependencies]` line asks for.

## tray-icon 0.26.1

Licence: MIT OR Apache-2.0, as upstream (`LICENSE-MIT`,
`LICENSE-APACHE`).

The patch, marked `chatq patch` in the source:

- `TrayIcon::window_uid` (`src/lib.rs`), Windows only: the uID the icon
  is registered under on `window_handle()`, from the Windows
  `TrayIcon::internal_id` (`src/platform_impl/windows/mod.rs`). tray-icon
  has no balloon call; the overlay sends `NIF_INFO` itself on that
  window and uID. Without the getter the spike asked Explorer for each
  uID from 1 to 16 (`tray::find_uid` in `native/spikes/overlay`),
  DEFERRED.md "tray-icon's private balloon id".

## softbuffer 0.4.8

Licence: MIT OR Apache-2.0, as upstream (`LICENSE-MIT`,
`LICENSE-APACHE`).

The patch, marked `chatq patch` in the source, macOS only:

- `BufferImpl::present` (`src/backends/cg.rs`) tells Core Graphics the
  picture's alpha is premultiplied, where upstream has it skipped.
  Slint's software renderer writes premultiplied alpha already; with it
  skipped, every see-through part of the overlay is drawn filled.

`.cargo-ok` (a registry marker) and upstream's `.github`, `.cargo` and
`.gitignore` are left out; `Cargo.lock` is ignored by
cargo for a path dependency.

## i-slint-renderer-software 1.18.1

Slint's software renderer. Licence: `GPL-3.0-only OR
LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`, as
upstream (`LICENSES/`); this repo takes it under GPL-3.0
(`native/overlay/deny.toml`), not its own MIT.

The patch of 2026-12-25, marked `chatq patch` in the source:

- `RenderToBuffer`'s `process_filled_path` and `process_stroked_path`
  (`lib.rs`) hand `path.rs` the dirty region cut to the item's clip, and
  `render_path_with_style` draws the path's mask in that alone. Upstream
  cuts rectangles and texts to it but not paths, so a path that reached
  into a part painted anew was drawn over itself, its soft edge thicker
  each time. A path with nothing in that part has no mask made.

Slint 1.19 has the same fix (its test
`path_partial_render_stays_in_dirty_region`), so this copy goes when the
pinned Slint does: DEFERRED.md "Slint's painter, a patched copy".

`.cargo-ok` (a registry marker) is left out; `Cargo.lock` is ignored by
cargo for a path dependency.
