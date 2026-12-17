use super::*;

#[test]
fn simulation_strength_survives_curves_and_detail_without_a_lut() {
    use crate::scene_linear_chain_curves::{
        maple_apply_chain_and_encode_display_curves_f32, maple_apply_chain_and_encode_window_f32,
        MapleChainWindow,
    };
    let (w, h) = (16, 12);
    let input = synthetic_input(w as usize, h as usize);
    let baseline = run_two_step(&input, w, h, &default_params());
    let window = MapleChainWindow {
        x: 0,
        y: 0,
        full_width: w,
        full_height: h,
    };
    for id in raw_core::portra400::stocks::IDS {
        let params = MapleAdjustmentParams {
            portra_400: raw_core::portra400::stocks::code(id).unwrap(),
            portra_strength: 64.0,
            portra_grain: raw_core::portra400::DEFAULT_GRAIN,
            ..default_params()
        };
        let expected = run_two_step(&input, w, h, &params);
        assert_ne!(expected, baseline, "{id} inactive");
        let mut output = vec![0.; input.len()];
        let null = std::ptr::null();
        let rc = unsafe {
            maple_apply_chain_and_encode_display_curves_f32(
                input.as_ptr(),
                w,
                h,
                &params,
                null,
                output.as_mut_ptr(),
            )
        };
        assert_eq!(rc, 0);
        assert_eq!(output, expected, "{id} curves");
        output.fill(0.);
        let rc = unsafe {
            maple_apply_chain_and_encode_window_f32(
                input.as_ptr(),
                w,
                h,
                &params,
                null,
                std::ptr::null(),
                0.,
                &window,
                std::ptr::null(),
                output.as_mut_ptr(),
            )
        };
        assert_eq!(rc, 0);
        assert_eq!(output, expected, "{id} detail");
    }
}
