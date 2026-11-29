using System;
using System.Runtime.InteropServices;

namespace Maple.WinUI.Native
{
    /// <summary>
    /// C-ABI mirror of raw-ffi's MapleSceneLinearBufferF32 (buffers.rs).
    /// Populated by maple_render_*_scene_linear_*_f32; the pixel and
    /// noise-profile allocations are Rust-owned — free the whole struct via
    /// RawFfi.maple_free_scene_linear_buffer_f32, never individually.
    /// </summary>
    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct MapleSceneLinearBufferF32
    {
        public float* f32_rgba;
        public nuint len_bytes;            // 16 * width * height
        public uint channels;              // always 4
        public uint bytes_per_pixel;       // always 16
        public uint width;
        public uint height;
        public float* noise_profile_data;  // owned by this struct; freed with it
        public uint noise_profile_len;
        public uint iso;
        public fixed float wb_frame_m_cold[9];
        public float wb_frame_cct_cold;
        public fixed float wb_frame_m_warm[9];
        public float wb_frame_cct_warm;
        public float wb_frame_scene_cct;   // <= 0 means the frame block is absent
        public float wb_frame_as_shot_tint;
        public fixed float wb_frame_render_cm[9];
        public fixed float wb_frame_render_forward_matrix[9];
        public fixed float wb_frame_render_scene_white_xyz[3];
        public fixed float wb_frame_render_cm_cold[9];
        public float wb_frame_render_cct_cold;
        public fixed float wb_frame_render_cm_warm[9];
        public float wb_frame_render_cct_warm;
        public fixed float wb_frame_render_fm_cold[9];
        public fixed float wb_frame_render_fm_warm[9];
        public float ae_gain;
        // Lens-correction decode signals (#2231, #3189) — pre-existing gap on
        // this mirror: the Rust struct appended `has_lens_corrections` and
        // `lens_correction_ca_inert` after `ae_gain` in #2231, but this C#
        // side was never updated to match, so `write_scene_linear_buf_f32`
        // has been writing those two fields into whatever came after this
        // struct's old end since #2231 landed. Added here alongside #3189's
        // new `lens_correction_distortion_inert` field, in the exact Rust
        // declaration order.
        public uint has_lens_corrections;
        public uint lens_correction_ca_inert;
        public uint lens_correction_distortion_inert;
        // Owned UTF-8 JSON, released with the scene-linear buffer (#3313).
        public byte* camera_support_json;
        public float whites_anchor_ev;
        public float nr_sampling_scale;
        public fixed float wb_frame_render_individual_cold[9];
        public fixed float wb_frame_render_individual_warm[9];
        // #6246: the developed frame's chroma NR grid origin (only its parity
        // is read); zero for a sensor-framed whole frame.
        public int nr_grid_origin_x;
        public int nr_grid_origin_y;
    }

    /// <summary>
    /// C-ABI mirror of raw-ffi's MapleCreativeTable (capture_creative.rs,
    /// #5377): one table's float offset into the creative wire, its
    /// hue/saturation/value divisions and its value-axis encoding. All-zero
    /// dims means the table is absent.
    /// </summary>
    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct MapleCreativeTable
    {
        public uint offset;
        public fixed uint dims[3];
        public uint srgb;
    }

    /// <summary>
    /// C-ABI mirror of raw-ffi's MapleCaptureCreative (capture_creative.rs,
    /// #5377): the creative stage of one capture decode. The host copies it
    /// verbatim and points every tick's <c>creative_ptr</c> at the copy; the
    /// table wire is interned per profile for the life of the process, so
    /// the copy owns nothing and is never freed field by field.
    /// </summary>
    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct MapleCaptureCreative
    {
        public uint present;
        public uint highlight_recovery;
        public float ae_gain;
        public fixed float as_shot_neutral[3];
        public uint illuminant;
        public uint illuminant_cct;
        public fixed float color_matrix[9];
        public uint has_forward_matrix;
        public fixed float forward_matrix[9];
        public float scene_cct;
        public fixed float scene_white_xyz[3];
        public uint has_cm_endpoints;
        public fixed float cm_cold[9];
        public float cct_cold;
        public fixed float cm_warm[9];
        public float cct_warm;
        public uint has_fm_cold;
        public fixed float fm_cold[9];
        public uint has_fm_warm;
        public fixed float fm_warm[9];
        public uint has_frame;
        public uint frame_has_endpoints;
        public fixed float frame_m_cold[9];
        public float frame_cct_cold;
        public fixed float frame_m_warm[9];
        public float frame_cct_warm;
        public fixed float frame_cm_as_shot[9];
        public float frame_scene_cct;
        public float frame_scene_tint;
        public fixed float frame_render_cm[9];
        public uint as_shot_table;         // 0 none, 1 hsm, 2 endpoints lerped at scene_cct
        public MapleCreativeTable hsm;
        public MapleCreativeTable cold;
        public MapleCreativeTable warm;
        public MapleCreativeTable look;
        public float* tables;              // process-lifetime; never freed by the host
        public nuint tables_len;
        public fixed float individual_cold[9];
        public fixed float individual_warm[9];
    }

    /// <summary>
    /// C-ABI mirror of raw-ffi's MapleCaptureBufferF32 (capture_creative.rs,
    /// #5377), populated by maple_render_*_capture*_f32: the capture result
    /// in the fixed as-shot basis plus the creative stage that renders it.
    /// <c>scene.ae_gain</c> is the creative stage's gain, which the pixels do
    /// not carry. Free with RawFfi.maple_free_capture_buffer_f32.
    /// </summary>
    [StructLayout(LayoutKind.Sequential)]
    public struct MapleCaptureBufferF32
    {
        public MapleSceneLinearBufferF32 scene;
        public MapleCaptureCreative creative;
    }

    /// <summary>
    /// C-ABI mirror of raw-ffi's MapleToneCurves (scene_linear_chain_curves.rs,
    /// #2576): flat [x0,y0,x1,y1,...] knot lists for the curves-aware CPU chain
    /// entry; len counts floats (2× points). Null/empty = identity.
    /// `display_*` fields (#2232) carry the display-referred
    /// `crs:ToneCurvePV2012*` curves — appended at the struct tail per the
    /// offset-stable ABI convention, same wire shape as the scene-linear
    /// fields above.
    /// </summary>
    [StructLayout(LayoutKind.Sequential)]
    public unsafe struct MapleToneCurves
    {
        public float* luma_ptr;
        public nuint luma_len;
        public float* red_ptr;
        public nuint red_len;
        public float* green_ptr;
        public nuint green_len;
        public float* blue_ptr;
        public nuint blue_len;
        public uint mode;                  // 0 = PerChannel, 1 = RatioPreserving
        public float* display_luma_ptr;
        public nuint display_luma_len;
        public float* display_red_ptr;
        public nuint display_red_len;
        public float* display_green_ptr;
        public nuint display_green_len;
        public float* display_blue_ptr;
        public nuint display_blue_len;
        // #4738: parametric tone curve regions + splits (tail, additive).
        // Zero-initialised = identity regions, and an all-zero split trio
        // means the 25/50/75 defaults on the Rust side.
        public float parametric_highlights;
        public float parametric_lights;
        public float parametric_darks;
        public float parametric_shadows;
        public float parametric_shadow_split;
        public float parametric_midtone_split;
        public float parametric_highlight_split;
        public float* color_curve_hue_vs_hue_ptr;
        public nuint color_curve_hue_vs_hue_len;
        public float* color_curve_hue_vs_sat_ptr;
        public nuint color_curve_hue_vs_sat_len;
        public float* color_curve_hue_vs_luma_ptr;
        public nuint color_curve_hue_vs_luma_len;
        public float* color_curve_luma_vs_sat_ptr;
        public nuint color_curve_luma_vs_sat_len;
        public float* color_curve_sat_vs_sat_ptr;
        public nuint color_curve_sat_vs_sat_len;
        public float* color_curve_sat_vs_luma_ptr;
        public nuint color_curve_sat_vs_luma_len;
    }

    /// <summary>
    /// C-ABI mirror of raw-ffi's MapleGpuLiveSession (gpu_live.rs): an opaque
    /// handle struct the host allocates and maple_gpu_live_open fills in.
    /// </summary>
    [StructLayout(LayoutKind.Sequential)]
    public struct MapleGpuLiveSession
    {
        public IntPtr inner;
    }

    /// <summary>
    /// C-ABI mirror of raw-ffi's MapleAutoAdjustments (auto_adjustments.rs):
    /// one-shot AUTO recommendation. The returned exposure REPLACES the
    /// auto-exposure anchor — the caller must also set AutoExposure = Off.
    /// </summary>
    [StructLayout(LayoutKind.Sequential)]
    public struct MapleAutoAdjustments
    {
        public float exposure;
        public float temperature;
        public float tint;
        public float contrast;
        public float highlights;
        public float shadows;
        public float whites;
        public float blacks;
    }

    /// <summary>
    /// C-ABI mirror of raw-ffi's MapleWbSample (white_balance_sample.rs,
    /// #2434): the neutral eyedropper's solved pair plus the derivation
    /// version the host stamps as `papp:WbAlgorithmVersion`. Filled by
    /// maple_sample_white_balance_oriented on rc 0 only.
    /// </summary>
    [StructLayout(LayoutKind.Sequential)]
    public struct MapleWbSample
    {
        public float temperature;
        public float tint;
        public uint algorithm_version;
    }

    /// <summary>
    /// C-ABI mirror of raw-ffi's MapleColorCurveSample (color_curve_sample.rs,
    /// #5041): stage-input Oklab coordinates for the secondary color curves
    /// eyedropper.
    /// </summary>
    [StructLayout(LayoutKind.Sequential)]
    public struct MapleColorCurveSample
    {
        public float u_h;
        public float u_c;
        public float u_l;
        public float l;
        public float c;
        public float hue_deg;
    }
}
