# Patched GPUI crates

`gpui` and `gpui_renderer_d3d11` are crates.io 0.3.0, with examples removed, and with Maple's zero-copy canvas patch on top. `src/desktop/Cargo.toml` selects them with `[patch.crates-io]`.

The first commit that added this folder holds the untouched upstream copies. Run `git log -- src/desktop/third_party` and diff against that commit to see every Maple change.

| Ticket | Crate                 | Change                                                                                                                                                                                                                                        |
| ------ | --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| #6519  | `gpui`                | `SharedHandle`, `SharedTextureFrame` and `PaintSurface::shared_texture` on Windows. `Window::paint_shared_texture` paints a D3D texture shared by another device.                                                                             |
| #6519  | `gpui_renderer_d3d11` | `shared_surfaces.rs` opens the texture and its two fences by NT handle. It waits on the producer's fence on the GPU, draws the texture with the polychrome sprite shaders, and signals the release fence. `draw_surfaces` was empty upstream. |

## Moving to a newer GPUI

1. Copy the new upstream crates over these folders and commit them unchanged.
2. Re-apply the diff from the table above.
3. Run `cargo clippy --target x86_64-pc-windows-msvc --example editor-canvas` from `src/desktop`. If `ml64.exe` is missing on Linux, set `CARGO_FEATURE_PURE=1`.
