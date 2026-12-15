use super::super::model::{
    apply_model, ciede2000, srgb_linear_to_lab, HueChromaField, CHROMA_BINS, FIELD_N, HUE_BINS,
    LUMA_BINS,
};
use super::*;

// Original serial calculation: independent of the parallel evaluator and its scratch.
fn serial_reference(pairs: &[DisplayPair], model: &AcrModel) -> f32 {
    let inverse = M_REC2020_TO_SRGB.inverse().unwrap();
    let mut total = 0.0f64;
    for pair in pairs {
        let (source, target) = decode_pair(pair, &inverse);
        let predicted = M_REC2020_TO_SRGB.mul_vec(apply_model(model, source));
        let predicted = predicted.map(|value| value.clamp(0.0, 1.0));
        let error = ciede2000(srgb_linear_to_lab(target), srgb_linear_to_lab(predicted));
        total += (error as f64) * (error as f64);
    }
    if pairs.is_empty() {
        0.0
    } else {
        (total / pairs.len() as f64).sqrt() as f32
    }
}

#[test]
fn parallel_rms_matches_original_serial_order_across_chunks_and_threads() {
    let model = AcrModel {
        tonescale: Tonescale {
            knots_log2: vec![-10.0, -5.0, 0.0, 2.0],
            values: vec![0.001, 0.06, 0.9, 3.5],
        },
        field: HueChromaField {
            hue_bins: HUE_BINS,
            chroma_bins: CHROMA_BINS,
            luma_bins: LUMA_BINS,
            delta_h_deg: (0..FIELD_N).map(|i| (i % 13) as f32 - 6.0).collect(),
            sat_scale: (0..FIELD_N).map(|i| 0.8 + (i % 7) as f32 * 0.05).collect(),
        },
        stats: FitStats {
            patches_used: 0,
            patches_clipped: 0,
            fit_rms_de: None,
            overlap_rms_rel: None,
        },
    };
    let pairs: Vec<_> = (0..131_079u32)
        .map(|i| {
            let unit =
                |salt| (i.wrapping_mul(1_664_525).wrapping_add(salt) % 65_536) as f32 / 65_535.0;
            DisplayPair {
                maple: [unit(0), unit(1013), unit(7919)],
                jpeg: [unit(32749), unit(991), unit(4441)],
            }
        })
        .collect();
    for threads in [1, 2, 4] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        for count in [0, 1, 4095, 4096, 4097, 65_535, 65_536, 65_537, 131_079] {
            let input = &pairs[..count];
            let reference_started = std::time::Instant::now();
            let expected = serial_reference(input, &model);
            let reference_ms = reference_started.elapsed().as_secs_f64() * 1000.0;
            let parallel_started = std::time::Instant::now();
            let actual = pool
                .install(|| {
                    compute_fit_rms_de_from_pairs(
                        input,
                        &model.tonescale,
                        &model.field,
                        CancelToken::never(),
                    )
                })
                .unwrap();
            let parallel_ms = parallel_started.elapsed().as_secs_f64() * 1000.0;
            if count == 131_079 {
                // Single ordered diagnostic sample; correctness, not speed, is gated.
                eprintln!(
                    "rms pairs={count} threads={threads} serial_ms={reference_ms:.4} parallel_ms={parallel_ms:.4}"
                );
            }
            assert_eq!(
                actual.to_bits(),
                expected.to_bits(),
                "count={count}, threads={threads}"
            );
        }
    }
}

/// The Auto render skips the self-check; the diagnostic entry keeps it, and
/// either survives the JSON round trip.
#[test]
fn only_the_diagnostic_fit_runs_the_rms_self_check() {
    let pairs: Vec<_> = (0..4_096u32)
        .map(|i| {
            let unit =
                |salt| (i.wrapping_mul(1_664_525).wrapping_add(salt) % 65_536) as f32 / 65_535.0;
            let grey = unit(0);
            DisplayPair {
                maple: [grey, unit(1013) * 0.5 + grey * 0.5, grey],
                jpeg: [grey, unit(1013) * 0.5 + grey * 0.5, grey],
            }
        })
        .collect();
    let render = solve_acr_model_from_display_pairs_cancellable(&pairs, CancelToken::never())
        .expect("render fit");
    let diagnostic = solve_acr_model_from_display_pairs(&pairs).expect("diagnostic fit");
    assert_eq!(render.stats.fit_rms_de, None);
    assert_eq!(
        diagnostic.stats.fit_rms_de,
        Some(
            compute_fit_rms_de_from_pairs(
                &pairs,
                &render.tonescale,
                &render.field,
                CancelToken::never()
            )
            .unwrap()
        )
    );
    for model in [&render, &diagnostic] {
        let parsed = AcrModel::from_json(&model.to_json()).expect("round trip");
        assert_eq!(
            parsed.stats.fit_rms_de.map(|rms| format!("{rms:.4}")),
            model.stats.fit_rms_de.map(|rms| format!("{rms:.4}"))
        );
    }
}

/// The solver as it was before each pair was decoded once: three decodes of
/// every pair (neutral samples, luminances, sweep). Kept independent of the
/// shared sample helpers so a change to either fails bit-exactly.
fn triple_decode_reference(pairs: &[DisplayPair]) -> (Tonescale, HueChromaField) {
    let inverse = M_REC2020_TO_SRGB.inverse().unwrap();
    let neutral = neutral_samples_from_pairs(pairs);
    let luminances: Vec<f32> = pairs
        .iter()
        .map(|pair| rec2020_luma(decode_pair(pair, &inverse).0))
        .collect();
    let mut tonescale = fit_tonescale_with_range(
        &neutral,
        KnotRange::from_scene_luminances(&luminances),
        BinEstimate::Median,
    )
    .unwrap();
    shape_tonescale_for_display_domain(&mut tonescale);
    let sweep: Vec<SweepSample> = pairs
        .iter()
        .map(|pair| {
            let (scene_rec2020, display_srgb) = decode_pair(pair, &inverse);
            SweepSample {
                scene_rec2020,
                display_srgb,
            }
        })
        .collect();
    let (field, _, _) = super::super::field::fit_field(&sweep, &tonescale, PAIRS_SHRINK_K);
    (tonescale, field)
}

#[test]
fn decoding_each_pair_once_fits_the_same_model_bit_for_bit() {
    let pairs: Vec<_> = (0..40_003u32)
        .map(|i| {
            let unit =
                |salt| (i.wrapping_mul(1_664_525).wrapping_add(salt) % 65_536) as f32 / 65_535.0;
            let maple = match i % 11 {
                0 => [unit(0); 3],
                1 => [f32::NAN, 0.5, 0.5],
                2 => [-0.25, unit(7), 0.0],
                3 => [unit(0), unit(0) * 0.97, unit(0) * 1.02],
                _ => [unit(0), unit(1013), unit(7919)],
            };
            DisplayPair {
                maple,
                jpeg: [unit(991), unit(4441), unit(32749)],
            }
        })
        .collect();
    let (tonescale, field) = triple_decode_reference(&pairs);
    let bits = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    for threads in [1, 4] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        let model = pool
            .install(|| {
                solve_acr_model_from_display_pairs_cancellable(&pairs, CancelToken::never())
            })
            .expect("fit");
        assert_eq!(
            bits(&model.tonescale.knots_log2),
            bits(&tonescale.knots_log2)
        );
        assert_eq!(bits(&model.tonescale.values), bits(&tonescale.values));
        assert_eq!(bits(&model.field.delta_h_deg), bits(&field.delta_h_deg));
        assert_eq!(bits(&model.field.sat_scale), bits(&field.sat_scale));
    }
}
