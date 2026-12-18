# Patched GPUI crates

`gpui`, `gpui_platform_apple`, `gpui_renderer_d3d11` and `gpui_renderer_wgpu` are crates.io 0.3.0, with examples and benches removed, and with Maple's zero-copy canvas patch on top. `src/desktop/Cargo.toml` selects them with `[patch.crates-io]`.

The first commit that added this folder holds the untouched upstream copies. Run `git log -- src/desktop/third_party` and diff against that commit to see every Maple change.

| Ticket | Crate                 | Change                                                                                                                                                                                                                                                                                                                                  |
| ------ | --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| #6519  | `gpui`                | `SharedHandle`, `SharedTextureFrame` and `PaintSurface::shared_texture` on Windows. `Window::paint_shared_texture` paints a D3D texture shared by another device.                                                                                                                                                                       |
| #6519  | `gpui_renderer_d3d11` | `shared_surfaces.rs` opens the texture and its two fences by NT handle. It waits on the producer's fence on the GPU, draws the texture with the polychrome sprite shaders, and signals the release fence. `draw_surfaces` was empty upstream.                                                                                           |
| #6520  | `gpui`                | On Linux, `SharedTextureFrame` carries an exported Vulkan memory fd, the image size and layout, the device UUID and the image's return counter.                                                                                                                                                                                         |
| #6520  | `gpui_renderer_wgpu`  | `shared_surfaces.rs` imports the fd as a linear Vulkan image on GPUI's own device and wraps it as a wgpu texture. It acquires the image from `VK_QUEUE_FAMILY_EXTERNAL`, draws it with the polychrome sprite pipeline, and returns it once a frame no longer draws it. A thread waits for the return on the GPU and raises the counter. |
| #6518  | `gpui`                | On macOS, `SurfaceRelease` and `PaintSurface::release`. `Window::paint_shared_surface` paints an IOSurface-backed pixel buffer another GPU producer renders into, and says when it is done with it.                                                                                                                                     |
| #6518  | `gpui_platform_apple` | `draw_surfaces` also draws one-plane `32BGRA` and `64RGBAHalf` pixel buffers, with a new `rgb_surface_fragment`. Upstream drew only biplanar YCbCr video. Each frame's completion handler raises the `released` counter of every shared surface it drew.                                                                                |
| #6678  | `gpui`                | `aria_live` on interactive elements sets AccessKit's `live` on the node, so a status line is announced when its name changes.                                                                                                                                                                                                           |

## Moving to a newer GPUI

1. Copy the new upstream crates over these folders and commit them unchanged.
2. Re-apply the diff from the table above.
3. Run `cargo clippy --target x86_64-pc-windows-msvc --example editor-canvas` from `src/desktop`, and `cargo clippy --example editor-canvas` on a Mac. If `ml64.exe` is missing on Linux, set `CARGO_FEATURE_PURE=1`.
