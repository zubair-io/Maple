using System;
using System.Runtime.InteropServices;

namespace Maple.WinUI.Native
{
    /// <summary>
    /// P/Invoke bindings for raw_ffi.dll — the Rust core (`src/raw-pipeline/raw-ffi`)
    /// built as a cdylib via `cargo build --release -p raw-ffi --features gpu`.
    /// All entries are cdecl; i32 returns use 0 = success with the message
    /// available from maple_last_error() on the SAME thread as the failing call.
    /// </summary>
    public static unsafe partial class RawFfi
    {
        private const string Dll = "raw_ffi.dll";

        /// <summary>
        /// Guards the hand-mirrored struct sizes against drift from the Rust
        /// declarations (fields are append-only at the tail). Call once at
        /// startup; RawFfiLayoutTests checks every field offset.
        /// </summary>
        public static void VerifyAbi()
        {
            RequireSize(sizeof(MapleAdjustmentParams), 824, "MapleAdjustmentParams", "scene_linear_chain.rs");
            RequireSize(sizeof(MapleGpuLiveParams), 1232, "MapleGpuLiveParams", "gpu_live/repr.rs");
            RequireSize(sizeof(MapleSceneLinearBufferF32), 488, "MapleSceneLinearBufferF32", "buffers.rs");
            RequireSize(sizeof(MapleCaptureCreative), 632, "MapleCaptureCreative", "capture_creative.rs");
            RequireSize(sizeof(MapleCaptureBufferF32), 1120, "MapleCaptureBufferF32", "capture_creative.rs");
            RequireSize(sizeof(MapleCanvasSize), 16, "MapleCanvasSize", "canvas_math.rs");
            RequireSize(sizeof(MapleCanvasPoint), 16, "MapleCanvasPoint", "canvas_math.rs");
            RequireSize(sizeof(MapleCanvasRect), 32, "MapleCanvasRect", "canvas_math.rs");
            RequireSize(sizeof(MapleCanvasInsets), 32, "MapleCanvasInsets", "canvas_zoom_insets.rs");
            RequireSize(sizeof(MapleCanvasZoomContext), 112, "MapleCanvasZoomContext", "canvas_zoom.rs");
            RequireSize(sizeof(MapleCanvasZoomState), 176, "MapleCanvasZoomState", "canvas_zoom.rs");
            RequireSize(sizeof(MapleCanvasZoomTransition), 184, "MapleCanvasZoomTransition", "canvas_zoom.rs");
            RequireSize(sizeof(MapleCanvasMathInput), 64, "MapleCanvasMathInput", "canvas_math.rs");
            RequireSize(sizeof(MapleCanvasMathResult), 152, "MapleCanvasMathResult", "canvas_math.rs");
        }

        private static void RequireSize(int actual, int expected, string name, string rustFile)
        {
            if (actual != expected)
                throw new InvalidOperationException(
                    $"{name} is {actual} bytes; the Rust ABI expects {expected}. " +
                    $"The C# mirror has drifted from raw-ffi/src/{rustFile}.");
        }

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr maple_last_error();

        public static string? LastError()
        {
            var ptr = maple_last_error();
            return ptr == IntPtr.Zero ? null : Marshal.PtrToStringUTF8(ptr);
        }

        // --- Decode: the capture decode (#5377; supports cancellation). The
        //     pixels stop before white balance and the camera profile; the
        //     returned creative stage renders them on every tick. ---

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_render_file_capture_sized_f32(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? xmpPath,
            uint maxLongEdge,
            int qualityPreview,
            IntPtr cancelFlag,
            MapleCaptureBufferF32* outBuffer);

        /// <summary>Frees the scene buffer's allocations of a capture buffer.
        /// The creative tables are shared and stay valid.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void maple_free_capture_buffer_f32(
            MapleCaptureBufferF32* buffer);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void maple_free_scene_linear_buffer_f32(
            MapleSceneLinearBufferF32* buffer);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_brush_rasterize(float* dabs, nuint dabCount, uint width, uint height, byte* output, nuint outputLength);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_mask_raster_register(byte* digest, uint width, uint height, byte* data, nuint dataLength);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void maple_mask_raster_release(uint rasterId);

        // --- Per-tick chain: capture basis (RAW) or scene-linear (raster) f32 in → display-encoded sRGB f32 out.
        //     Aliasing in/out is explicitly permitted for this fused entry. ---

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_apply_chain_and_encode_display_f32(
            float* inPtr, uint width, uint height,
            MapleAdjustmentParams* p, float* outPtr);

        // Curves-aware sibling (#2576): the scalars-only params ABI cannot
        // carry point tone curves, so they ride a second struct. Null curves
        // pointer == the scalar entry.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_apply_chain_and_encode_display_curves_f32(
            float* inPtr, uint width, uint height,
            MapleAdjustmentParams* p, MapleToneCurves* curves, float* outPtr);

        // --- Cancellation ---

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr maple_cancel_flag_new();

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void maple_cancel_flag_set(IntPtr flag);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void maple_cancel_flag_free(IntPtr flag);

        // --- Thumbnails / previews / export (file-output entries: no buffer
        //     ownership crosses the boundary; parent directory must exist) ---

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_render_thumbnail_preview_jpeg_to_file(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string outPath,
            uint maxPx, byte quality);

        // The shared `.maple/thumbs/` grid tier (#3083): AVIF, quality 0 =
        // the FFI default 55 — the #2690 on-share write contract.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_render_thumbnail_avif_to_file(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string outPath,
            uint maxPx, byte quality);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_render_develop_jpeg_to_file(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? xmpPath,
            uint maxPx, byte quality,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string outPath);

        // Scaled present (#2587 two-phase render): the surface stays at
        // (targetW, targetH) while half- or full-res sessions present into it
        // via the shader's bilinear upscale — no reconfigure on phase swaps.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_gpu_present_chain_winui_scaled(
            MapleGpuLiveSession* handle, MapleGpuLiveParams* p,
            IntPtr panelNative, IntPtr cancel, ulong surfaceGeneration,
            uint targetW, uint targetH);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_gpu_live_render(
            MapleGpuLiveSession* handle, MapleGpuLiveParams* p, byte* outputRgb);

        // Multi-format developed export (#2584): raw_core::export behind the
        // C ABI. format = "jpeg"|"tiff"|"png"; colorSpace = "srgb"|"display-p3";
        // maxLongEdge 0 = native resolution; quality 0 = default 92 (JPEG only).
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_export_developed_to_file(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? xmpPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string format,
            byte quality,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string colorSpace,
            uint maxLongEdge,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string outPath);

        // --- Histogram: 768 caller-owned u32 bins, channel-major R/G/B ---

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_histogram_file(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? xmpPath,
            uint* outBins);

        // --- GPU live chain + WinUI SwapChainPanel present (#2561) ---

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_gpu_live_open(
            float* pixels, uint width, uint height,
            MapleGpuLiveSession* handleOut);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void maple_gpu_live_close(
            MapleGpuLiveSession* handle);

        /// <summary>Render one edit on the live session and present it into the
        /// DXGI composition swapchain bound to the SwapChainPanel. panelNative
        /// is the ISwapChainPanelNative* (WinUI 3 DXInterop QI). 0 = presented;
        /// 4 = cancelled; any other nonzero = fall back to the CPU path.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_gpu_present_chain_winui(
            MapleGpuLiveSession* handle,
            MapleGpuLiveParams* p,
            IntPtr panelNative,
            IntPtr cancelFlag,
            ulong surfaceGeneration);

        // --- Auto Profile tail fit (#550/#924): separate curve + residual for
        //     the GPU live chain, composed display LUT for the CPU fallback.
        //     The sized fit also keys native caching by render cap. ---

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_gpu_fit_auto_profile_at_render_size(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? xmpPath,
            int qualityPreview, uint maxLongEdge,
            float* curveOut, int* curvePresent,
            float* lutOut, nuint lutCapacityFloats, uint* lutSize);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_gpu_fit_auto_profile_at_render_size_cancellable(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? xmpPath,
            int qualityPreview, uint maxLongEdge,
            float* curveOut, int* curvePresent,
            float* lutOut, nuint lutCapacityFloats, uint* lutSize,
            IntPtr cancelFlag);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_compose_auto_profile_lut(
            float* curve, nuint curveLength,
            float* residual, nuint residualLength, uint residualSize,
            uint size, float* output, nuint outputCapacityFloats);

        // --- AUTO adjustments ---

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_compute_auto_adjustments(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? xmpPath,
            int qualityPreview,
            out MapleAutoAdjustments outAuto);

        // --- Neutral white-balance sampler (#2434) ---

        /// <summary>
        /// The eyedropper. `nx`/`ny` are normalised [0, 1] in the UNCROPPED,
        /// EXIF-oriented frame — the frame the viewport presents (the
        /// capture decode is oriented, `maple_render_file_capture_sized_f32`) —
        /// and raw-ffi maps them back onto the sensor itself, the same entry
        /// Apple's `WhiteBalanceSampler` calls. `xmpPath` is the current edit
        /// model (a probe sidecar), so the sample develops with the user's
        /// lens/decode settings. Return codes: 0 ok; 11 outside the image;
        /// 12 clipped; 13 too dark; 14 outside the slider domain; anything
        /// else a read/decode failure — `maple_last_error()` carries the
        /// message on the calling thread. `Services/WhiteBalanceSampler.cs`
        /// wraps this.
        /// </summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_sample_white_balance_oriented(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? xmpPath,
            float nx,
            float ny,
            out MapleWbSample outSample);

        /// <summary>
        /// Stage-input eyedropper for the Oklab secondary color curves (#5041).
        /// Evaluates upstream stages through 8-band HSL and returns normalized
        /// Oklab coordinates at (nx, ny) in the uncropped oriented frame.
        /// </summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_sample_color_curve_oriented(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string rawPath,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? xmpPath,
            float nx,
            float ny,
            out MapleColorCurveSample outSample);

        // --- Filename-template engine (#2628): shared with Apple (C-FFI) and
        //     the Self Hosted API (bun:ffi) via the same raw-ffi symbol.
        //     Pure string logic, no filesystem access. Used directly (no
        //     template) for single-asset inline rename (#2639) — see
        //     Services/FilenameValidation.cs. ---

        /// <summary>0 = valid single filesystem path component. Non-zero:
        /// see raw-ffi/src/filename.rs's `maple_validate_filename` doc
        /// comment for the exact code table (empty / path separator /
        /// leading dot / trailing dot-or-space / reserved device name);
        /// -1 = name was null or not valid UTF-8. maple_last_error() carries
        /// the human-readable reason on any non-zero return.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_validate_filename(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string name);

        // --- Filename-template rendering (#2642, batch rename): the
        //     `_buf` counterpart to maple_render_filename_template — a
        //     caller-owned output buffer instead of a heap-allocated
        //     MapleFilenameResult, so there is nothing to free on this side
        //     (mirrors the Self Hosted API's bun:ffi shim, which uses this
        //     same `_buf` entry for the identical reason — see
        //     raw-ffi/src/filename.rs's doc comment on why
        //     maple_render_filename_template_buf exists as a sibling of the
        //     by-value-struct maple_render_filename_template). No pointer
        //     types in this signature (IntPtr for the output buffer, `out
        //     nuint` for its written length) so calling it needs no
        //     `unsafe` context, same as maple_validate_filename above. ---

        /// <summary>Render one filename from a batch-rename template
        /// (shared with Apple/Web/the Self Hosted API via the same
        /// raw-core engine). 0 = success, with the rendered UTF-8 bytes (NOT
        /// null-terminated) written to <paramref name="outBuf"/> and their
        /// length to <paramref name="outLen"/>. Non-zero: see
        /// raw-ffi/src/filename.rs's `maple_render_filename_template` doc
        /// comment for the exact code table (1-8), plus 9 = rendered name
        /// exceeds <paramref name="outCap"/>; -1 = a required pointer was
        /// null or not valid UTF-8. `maple_last_error()` carries the
        /// human-readable reason on any non-zero return. <paramref
        /// name="capturedAt"/> may be null — every `{date:FORMAT}` token
        /// then renders its documented fallback text instead of failing the
        /// call.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int maple_render_filename_template_buf(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string template,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string originalStem,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string ext,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? capturedAt,
            ulong sequenceStart,
            ulong sequenceIndex,
            nuint sequencePadWidth,
            IntPtr outBuf,
            nuint outCap,
            out nuint outLen);
    }
}
