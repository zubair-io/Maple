//! Resident preview lifecycle on actual shared RAW preparation and GPU chain.
use maple_gpu_preview::gpu_preview::GpuPreview;
use raw_core::types::adjustment::AdjustmentModel;
use raw_gpu::{CancelToken, GpuContext};

#[test]
fn slider_reuses_upload_and_cancel_does_not_present() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../test-fixtures/batch-transfer/source.dng");
    let bytes = std::fs::read(&path).unwrap();
    let raw = raw_core::decode::decode(&path).unwrap();
    let gpu = GpuContext::new_blocking().unwrap();
    let model = AdjustmentModel::default();
    let mut preview = GpuPreview::open(&gpu, &raw, &bytes, "dng", &model, 32).unwrap();
    assert!(preview
        .render(&gpu, &raw, &bytes, "dng", &model, &CancelToken::new())
        .unwrap());
    let edited = AdjustmentModel {
        exposure: 1.0,
        ..model.clone()
    };
    assert!(preview
        .render(&gpu, &raw, &bytes, "dng", &edited, &CancelToken::new())
        .unwrap());
    assert_eq!(preview.upload_count(), 1);
    let warm_allocations = preview.pool_alloc_count(&gpu);
    assert!(preview
        .render(&gpu, &raw, &bytes, "dng", &edited, &CancelToken::new())
        .unwrap());
    assert_eq!(preview.pool_alloc_count(&gpu), warm_allocations);
    let presented = preview.target().dispatch_alloc_count();
    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert!(!preview
        .render(&gpu, &raw, &bytes, "dng", &edited, &cancelled)
        .unwrap());
    assert_eq!(preview.target().dispatch_alloc_count(), presented);
    let upstream = AdjustmentModel {
        capture_sharpening_amount: 65.0,
        ..model
    };
    assert!(preview
        .render(&gpu, &raw, &bytes, "dng", &upstream, &CancelToken::new())
        .unwrap());
    assert_eq!(preview.upload_count(), 2);
    for (profile, expected_uploads) in [
        (raw_core::types::Profile::Neutral, 3),
        (raw_core::types::Profile::Auto, 4),
    ] {
        let changed = AdjustmentModel {
            profile,
            ..Default::default()
        };
        assert!(preview
            .render(&gpu, &raw, &bytes, "dng", &changed, &CancelToken::new())
            .unwrap());
        assert_eq!(preview.upload_count(), expected_uploads);
        assert!(preview
            .render(&gpu, &raw, &bytes, "dng", &changed, &CancelToken::new())
            .unwrap());
        assert_eq!(
            preview.upload_count(),
            expected_uploads,
            "steady profile must reuse its prefix"
        );
    }

    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}
