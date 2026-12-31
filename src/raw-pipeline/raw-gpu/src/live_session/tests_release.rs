//! #6933: replacing a session hands its memory back at once.
use super::*;
use crate::full_chain::oracle::Case;

fn inputs(dehaze: f32) -> FullChainInputs<'static> {
    Case {
        model: raw_core::types::AdjustmentModel {
            clarity: 40.0,
            shadows: 30.0,
            dehaze,
            ..Default::default()
        },
        capture: None,
        curve: None,
        lut: raw_core::view::auto_profile::lut::ColorLut::identity(2),
        wb_method: raw_core::types::WbMethod::Cat16,
        film_lut: None,
        film_strength: 0.0,
    }
    .gpu_inputs()
}

fn session(ctx: &GpuContext, edge: u32) -> LiveSession {
    let pixels = [0.2, 0.4, 0.6, 1.0].repeat((edge * edge) as usize);
    let session = LiveSession::new(ctx, &pixels, edge, edge).unwrap();
    session.reserve_resume_cut(ctx);
    session
}

fn render(ctx: &GpuContext, session: &LiveSession, dehaze: f32) -> Vec<u8> {
    let frame = session.render_to_buffer(ctx, &inputs(dehaze), &CancelToken::new());
    frame.unwrap().unwrap()
}

#[test]
fn a_released_session_leaves_nothing_pooled_and_the_others_untouched() {
    let ctx = GpuContext::new_blocking().unwrap();
    let kept = session(&ctx, 32);
    let before = render(&ctx, &kept, 40.0);
    let held = ctx.frame_pool.borrow().retained_bytes();
    for edge in [48, 64, 40] {
        let old = session(&ctx, edge);
        render(&ctx, &old, 0.0);
        render(&ctx, &old, 40.0);
        assert!(ctx.frame_pool.borrow().retained_bytes() > held);
        old.release(&ctx);
        assert_eq!(ctx.frame_pool.borrow().retained_bytes(), held);
        assert!(!old.resume_cut_reserved());
    }
    let warmed = kept.pool_alloc_count(&ctx);
    assert_eq!(render(&ctx, &kept, 40.0), before);
    assert_eq!(kept.pool_alloc_count(&ctx), warmed);
}

#[test]
fn a_session_renders_the_same_after_its_working_buffers_go() {
    let ctx = GpuContext::new_blocking().unwrap();
    let live = session(&ctx, 32);
    let before = render(&ctx, &live, 40.0);
    live.release_working_buffers(&ctx);
    assert_eq!(ctx.frame_pool.borrow().retained_bytes(), 0);
    assert_eq!(render(&ctx, &live, 40.0), before);
}
