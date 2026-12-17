//! Recipe render binding. The job ledger owns final naming and atomic publication.
use crate::error::{set_last_error, with_large_stack};
use raw_core::export_recipe::{
    derivative_avif_with_recipe, export_bytes_with_recipe, ExportRecipe,
};
use std::{
    ffi::{c_char, CStr},
    io::Write,
    path::Path,
};

unsafe fn text(ptr: *const c_char) -> Result<String, String> {
    if ptr.is_null() {
        return Err("missing export argument".into());
    }
    CStr::from_ptr(ptr)
        .to_str()
        .map(str::to_owned)
        .map_err(|e| e.to_string())
}

/// Render a source under immutable XMP and a validated recipe to an exclusively
/// created staging file. The caller owns cleanup and final publication.
/// # Safety
/// Each non-null pointer must be a valid NUL-terminated UTF-8 string for this call.
#[no_mangle]
pub unsafe extern "C" fn maple_export_recipe_to_file(
    raw_path: *const c_char,
    xmp_xml: *const c_char,
    recipe_json: *const c_char,
    film_path: *const c_char,
    out_path: *const c_char,
) -> i32 {
    export_to_file(
        raw_path,
        xmp_xml,
        recipe_json,
        film_path,
        out_path,
        export_bytes_with_recipe,
    )
}

/// [`maple_export_recipe_to_file`] for a cached thumbnail or preview: an AVIF
/// recipe encoded at the speed of its long-edge tier
/// (`raw_core::export_recipe::derivative_avif_with_recipe`).
/// # Safety
/// As [`maple_export_recipe_to_file`].
#[no_mangle]
pub unsafe extern "C" fn maple_export_recipe_derivative_to_file(
    raw_path: *const c_char,
    xmp_xml: *const c_char,
    recipe_json: *const c_char,
    film_path: *const c_char,
    out_path: *const c_char,
) -> i32 {
    export_to_file(
        raw_path,
        xmp_xml,
        recipe_json,
        film_path,
        out_path,
        derivative_avif_with_recipe,
    )
}

type Export = fn(
    &[u8],
    &str,
    &raw_core::AdjustmentModel,
    &ExportRecipe,
    Option<&raw_core::film::FilmLut>,
) -> Result<raw_core::export::ExportedImage, String>;

unsafe fn export_to_file(
    raw_path: *const c_char,
    xmp_xml: *const c_char,
    recipe_json: *const c_char,
    film_path: *const c_char,
    out_path: *const c_char,
    export: Export,
) -> i32 {
    let inputs = (|| -> Result<_, String> {
        Ok((
            text(raw_path)?,
            text(xmp_xml)?,
            text(recipe_json)?,
            if film_path.is_null() {
                None
            } else {
                Some(text(film_path)?)
            },
            text(out_path)?,
        ))
    })();
    let (source, xml, json, film_path, output) = match inputs {
        Ok(values) => values,
        Err(e) => {
            set_last_error(e);
            return 1;
        }
    };
    with_large_stack(move || {
        let result = (|| -> Result<(), String> {
            let recipe = ExportRecipe::parse(&json)?;
            recipe.validate()?;
            let model = if xml.is_empty() {
                raw_core::AdjustmentModel::default()
            } else {
                raw_core::xmp::parse(&xml).map_err(|e| e.to_string())?
            };
            let film = if model.film_look.is_empty()
                || raw_core::portra400::stocks::code(&model.film_look).is_some()
            {
                None
            } else {
                if !model
                    .film_look
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    return Err("invalid film LUT id".into());
                }
                let directory = film_path
                    .as_deref()
                    .ok_or("film LUT directory unavailable")?;
                let path = Path::new(directory).join(format!("{}.mlut", model.film_look));
                Some(
                    raw_core::film::decode_mlut(
                        &std::fs::read(&path)
                            .map_err(|e| format!("film LUT {}: {e}", path.display()))?,
                    )
                    .map_err(|e| e.to_string())?,
                )
            };
            let bytes = std::fs::read(&source).map_err(|e| format!("original read: {e}"))?;
            let ext = Path::new(&source)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let exported = export(&bytes, ext, &model, &recipe, film.as_ref())?;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)
                .map_err(|e| format!("create export staging file: {e}"))?;
            file.write_all(&exported.bytes)
                .and_then(|()| raw_core::output_file::sync_durably(&file))
                .map_err(|e| format!("write export staging file: {e}"))?;
            Ok(())
        })();
        match result {
            Ok(()) => 0,
            Err(error) => {
                set_last_error(error);
                1
            }
        }
    })
}

/// Validate every required recipe field and supported execution capability without decoding.
/// Returns 0 on success, 1 on failure with same-thread `maple_last_error`.
/// # Safety
/// `recipe_json` must point to a NUL-terminated UTF-8 string, or be null (rejected).
#[no_mangle]
pub unsafe extern "C" fn maple_validate_export_recipe(recipe_json: *const c_char) -> i32 {
    crate::error::catch_panic_rc("maple_validate_export_recipe", || {
        let result = text(recipe_json)
            .and_then(|json| ExportRecipe::parse(&json))
            .and_then(|recipe| recipe.validate());
        match result {
            Ok(()) => 0,
            Err(error) => {
                set_last_error(error);
                1
            }
        }
    })
}

/// Whether a sidecar document parsed exactly as `maple_export_recipe_to_file`
/// parses it carries render adjustments. Returns 0 for the default model (an
/// empty or metadata-only sidecar), 1 when authored, and 4 with last-error when
/// the document does not parse.
/// # Safety
/// `xmp_xml` must point to a NUL-terminated UTF-8 string, or be null (rejected).
#[no_mangle]
pub unsafe extern "C" fn maple_xmp_has_render_adjustments(xmp_xml: *const c_char) -> i32 {
    crate::error::catch_panic_rc("maple_xmp_has_render_adjustments", || {
        let result = text(xmp_xml).and_then(|xml| {
            if xml.is_empty() {
                return Ok(false);
            }
            raw_core::xmp::parse(&xml)
                .map(|model| model.has_render_adjustments())
                .map_err(|e| format!("xmp parse: {e}"))
        });
        match result {
            Ok(authored) => i32::from(authored),
            Err(error) => {
                set_last_error(error);
                4
            }
        }
    })
}

/// Render the validated recipe's output name using the shared format extension and sequence.
/// Output is UTF-8, not NUL terminated. Returns 0 on success, 1 with last-error on failure.
/// # Safety
/// String pointers must be valid NUL-terminated UTF-8. `captured_at` may be null.
/// `out_buf` must address `out_cap` writable bytes and `out_len` a writable usize.
#[no_mangle]
pub unsafe extern "C" fn maple_export_recipe_filename_buf(
    recipe_json: *const c_char,
    original_stem: *const c_char,
    captured_at: *const c_char,
    sequence_index: u64,
    out_buf: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> i32 {
    crate::error::catch_panic_rc("maple_export_recipe_filename_buf", || {
        if out_len.is_null() || out_buf.is_null() {
            set_last_error("missing filename output buffer".into());
            return 1;
        }
        *out_len = 0;
        let result = (|| -> Result<(), String> {
            let recipe = ExportRecipe::parse(&text(recipe_json)?)?;
            recipe.validate()?;
            let stem = text(original_stem)?;
            let date = if captured_at.is_null() {
                None
            } else {
                Some(text(captured_at)?)
            };
            let name = recipe.filename(&stem, date.as_deref(), sequence_index)?;
            if name.len() > out_cap {
                return Err("filename output buffer is too small".into());
            }
            std::ptr::copy_nonoverlapping(name.as_ptr(), out_buf, name.len());
            *out_len = name.len();
            Ok(())
        })();
        match result {
            Ok(()) => 0,
            Err(error) => {
                set_last_error(error);
                1
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    #[test]
    fn raster_export_uses_captured_edits_and_never_overwrites_original_or_failed_output() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("original.jpg");
        let output = root.path().join("edited.png");
        let mut original = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut original)
            .encode(&[64; 16 * 16 * 3], 16, 16, image::ExtendedColorType::Rgb8)
            .unwrap();
        std::fs::write(&source, &original).unwrap();
        let source_c = CString::new(source.to_str().unwrap()).unwrap();
        let output_c = CString::new(output.to_str().unwrap()).unwrap();
        let xmp = CString::new(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Exposure2012="1"/></rdf:RDF></x:xmpmeta>"#).unwrap();
        let recipe = ExportRecipe {
            format: "png".into(),
            quality: None,
            ..Default::default()
        };
        let recipe = CString::new(serde_json::to_string(&recipe).unwrap()).unwrap();
        unsafe {
            assert_eq!(
                maple_export_recipe_to_file(
                    source_c.as_ptr(),
                    xmp.as_ptr(),
                    recipe.as_ptr(),
                    std::ptr::null(),
                    output_c.as_ptr()
                ),
                0
            );
        }
        let pixels = image::open(&output).unwrap().to_rgb8();
        assert!(
            pixels.pixels().all(|p| p[0] > 80),
            "captured exposure must affect export"
        );
        unsafe {
            assert_eq!(
                maple_export_recipe_to_file(
                    source_c.as_ptr(),
                    xmp.as_ptr(),
                    recipe.as_ptr(),
                    std::ptr::null(),
                    source_c.as_ptr()
                ),
                1
            );
        }
        assert_eq!(std::fs::read(&source).unwrap(), original);
        let invalid = CString::new(
            xmp.to_str()
                .unwrap()
                .replace("crs:Exposure2012=\"1\"", "crs:Contrast2012=\"20\""),
        )
        .unwrap();
        let failed = root.path().join("failed.png");
        let failed_c = CString::new(failed.to_str().unwrap()).unwrap();
        unsafe {
            assert_eq!(
                maple_export_recipe_to_file(
                    source_c.as_ptr(),
                    invalid.as_ptr(),
                    recipe.as_ptr(),
                    std::ptr::null(),
                    failed_c.as_ptr()
                ),
                1
            );
        }
        assert!(
            !failed.exists(),
            "unsupported settings must fail before output publication"
        );
        assert_eq!(std::fs::read(&source).unwrap(), original);
    }
    #[test]
    fn derivatives_encode_the_lossless_render_at_their_tier_speed() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("original.jpg");
        let mut original = Vec::new();
        let gradient: Vec<u8> = (0..96 * 64 * 3).map(|i| (i * 7 % 251) as u8).collect();
        image::codecs::jpeg::JpegEncoder::new(&mut original)
            .encode(&gradient, 96, 64, image::ExtendedColorType::Rgb8)
            .unwrap();
        std::fs::write(&source, &original).unwrap();
        let xmp = CString::new(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Exposure2012="0.5"/></rdf:RDF></x:xmpmeta>"#).unwrap();
        let path = |name: &str| CString::new(root.path().join(name).to_str().unwrap()).unwrap();
        let source_c = path("original.jpg");
        let run = |export: Export, format: &str, quality: Option<u32>, max: u32, out: &CString| {
            let recipe = ExportRecipe {
                format: format.into(),
                quality,
                max_long_edge: Some(max),
                ..Default::default()
            };
            let recipe = CString::new(serde_json::to_string(&recipe).unwrap()).unwrap();
            unsafe {
                export_to_file(
                    source_c.as_ptr(),
                    xmp.as_ptr(),
                    recipe.as_ptr(),
                    std::ptr::null(),
                    out.as_ptr(),
                    export,
                )
            }
        };
        for (max, speed) in [(512, 9), (1280, 6)] {
            let lossless = path(&format!("lossless-{max}.png"));
            let derivative = path(&format!("derivative-{max}.avif"));
            assert_eq!(
                run(export_bytes_with_recipe, "png", None, max, &lossless),
                0
            );
            assert_eq!(
                run(
                    derivative_avif_with_recipe,
                    "avif",
                    Some(55),
                    max,
                    &derivative
                ),
                0
            );
            let pixels = image::open(lossless.to_str().unwrap()).unwrap().to_rgb8();
            let expected =
                raw_core::avif::encode_with_speed(96, 64, pixels.as_raw(), 55, speed).unwrap();
            assert_eq!(
                std::fs::read(derivative.to_str().unwrap()).unwrap(),
                expected
            );
        }
        let jpeg = path("derivative.jpg");
        assert_eq!(
            run(derivative_avif_with_recipe, "jpeg", Some(90), 512, &jpeg),
            1
        );
        assert!(!root.path().join("derivative.jpg").exists());
    }
    #[test]
    fn metadata_only_sidecars_carry_no_render_adjustments() {
        let xml = |attributes: &str| {
            CString::new(format!(
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:papp="http://ns.justmaple.app/photo/1.0/" {attributes}><dc:subject><rdf:Bag><rdf:li>travel</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#
            ))
            .unwrap()
        };
        let has =
            |document: &CString| unsafe { maple_xmp_has_render_adjustments(document.as_ptr()) };
        assert_eq!(has(&CString::new("").unwrap()), 0);
        assert_eq!(
            has(&CString::new(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/></x:xmpmeta>"#).unwrap()),
            0
        );
        assert_eq!(
            has(&xml(
                r#"xmp:Rating="3" xmp:Label="Red" papp:Flag="pick" papp:Profile="Auto" crs:Version="11.0" crs:ProcessVersion="11.0" crs:HasSettings="True""#
            )),
            0
        );
        for edit in [
            r#"crs:Exposure2012="0.5""#,
            r#"crs:Temperature="6500""#,
            r#"papp:Profile="Neutral""#,
            r#"papp:FilmLook="color_negative_kodak_portra_400""#,
        ] {
            assert_eq!(has(&xml(edit)), 1, "{edit}");
        }
        assert_eq!(has(&xml(r#"papp:Profile="NotAProfile""#)), 4);
        assert_eq!(
            unsafe { maple_xmp_has_render_adjustments(std::ptr::null()) },
            4
        );
    }
    #[test]
    fn preflight_rejects_unsupported_choices_and_nulls_without_rendering() {
        let json = CString::new(serde_json::to_string(&ExportRecipe::default()).unwrap()).unwrap();
        unsafe {
            assert_eq!(maple_validate_export_recipe(json.as_ptr()), 0);
            assert_eq!(maple_validate_export_recipe(std::ptr::null()), 1);
        }
        let unsupported = CString::new(json.to_str().unwrap().replace("jpeg", "heic")).unwrap();
        unsafe {
            assert_eq!(maple_validate_export_recipe(unsupported.as_ptr()), 1);
        }
    }
    #[test]
    fn filename_buffer_uses_recipe_extension_and_stable_index_without_truncation() {
        let mut recipe = ExportRecipe::default();
        recipe.naming_template = "{original}_{n}.{ext}".into();
        let json = CString::new(serde_json::to_string(&recipe).unwrap()).unwrap();
        let stem = CString::new("sample").unwrap();
        let mut bytes = [0u8; 64];
        let mut len = 999;
        unsafe {
            assert_eq!(
                maple_export_recipe_filename_buf(
                    json.as_ptr(),
                    stem.as_ptr(),
                    std::ptr::null(),
                    7,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut len
                ),
                0
            );
            assert_eq!(&bytes[..len], b"sample_8.jpg");
            assert_eq!(
                maple_export_recipe_filename_buf(
                    json.as_ptr(),
                    stem.as_ptr(),
                    std::ptr::null(),
                    7,
                    bytes.as_mut_ptr(),
                    3,
                    &mut len
                ),
                1
            );
            assert_eq!(len, 0);
        }
    }
    #[test]
    fn headless_export_renders_a_brush_mask_from_its_dabs() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("original.jpg");
        let mut original = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut original, 100)
            .encode(&[64; 64 * 32 * 3], 64, 32, image::ExtendedColorType::Rgb8)
            .unwrap();
        std::fs::write(&source, &original).unwrap();
        let brush = |dabs: &str| {
            format!(
                r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:papp="http://ns.justmaple.app/photo/1.0/"><papp:BrushCorrections><rdf:Seq><rdf:li><rdf:Description crs:What="Correction" crs:CorrectionAmount="1" crs:CorrectionActive="True" crs:LocalExposure2012="2"><crs:CorrectionMasks><rdf:Seq><rdf:li crs:What="Mask/Paint" crs:MaskValue="1" papp:BrushVersion="1"{dabs}/></rdf:Seq></crs:CorrectionMasks></rdf:Description></rdf:li></rdf:Seq></papp:BrushCorrections></rdf:Description></rdf:RDF></x:xmpmeta>"#
            )
        };
        let render = |xmp: String, name: &str| {
            let output = root.path().join(name);
            let source_c = CString::new(source.to_str().unwrap()).unwrap();
            let output_c = CString::new(output.to_str().unwrap()).unwrap();
            let xmp = CString::new(xmp).unwrap();
            let recipe = ExportRecipe {
                format: "png".into(),
                quality: None,
                ..Default::default()
            };
            let recipe = CString::new(serde_json::to_string(&recipe).unwrap()).unwrap();
            let rc = unsafe {
                maple_export_recipe_to_file(
                    source_c.as_ptr(),
                    xmp.as_ptr(),
                    recipe.as_ptr(),
                    std::ptr::null(),
                    output_c.as_ptr(),
                )
            };
            assert_eq!(rc, 0);
            image::open(&output).unwrap().to_rgb8()
        };
        let unpainted = render(brush(""), "unpainted.png");
        let painted = render(brush(r#" papp:Dabs="0.1 0.5 0.15 0 1 0""#), "painted.png");
        assert_eq!(painted.get_pixel(60, 16), unpainted.get_pixel(60, 16));
        assert!(
            painted.get_pixel(6, 16)[0] > unpainted.get_pixel(6, 16)[0] + 40,
            "brushed region must brighten: {:?} vs {:?}",
            painted.get_pixel(6, 16),
            unpainted.get_pixel(6, 16)
        );
    }
}
