//! Content-addressed process cache. Hosts persist imported bytes and reload
//! them before opening a sidecar; no proprietary profile pack is bundled.

use super::{Fill, LensProfile, Resolution};
use crate::{
    cancel::CancelToken,
    pipeline::pano::opcode_apply::{scale_active_area, LensCorrectionScales},
    pipeline::pano::opcodes::ActiveAreaRect,
    types::adjustment::LensFrame,
    AdjustmentModel, Image, RawImage,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock, RwLock},
};

const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;
static CACHE: OnceLock<RwLock<BTreeMap<String, (usize, Arc<LensProfile>)>>> = OnceLock::new();

fn cache() -> &'static RwLock<BTreeMap<String, (usize, Arc<LensProfile>)>> {
    CACHE.get_or_init(|| RwLock::new(BTreeMap::new()))
}

/// Isolated native workers call this between jobs, before registering the next
/// sidecar's profile. A resolution already in progress retains its own Arc.
pub fn clear_cache() -> Result<(), String> {
    cache()
        .write()
        .map_err(|_| "LCP cache lock failed")?
        .clear();
    Ok(())
}

/// A parsed `papp:LensProfile` value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProfileRef<'a> {
    /// `lcp1:<BLAKE3>` / `lcp1-ack:<BLAKE3>` — an imported document.
    Lcp { id: &'a str, acknowledged: bool },
    /// `lensfun1:<maker>/<lens>@<mount>` — a manual pick from the bundle.
    Lensfun { slug: &'a str },
}

pub fn parse_reference(reference: &str) -> Result<ProfileRef<'_>, String> {
    if let Some(slug) = reference.strip_prefix("lensfun1:") {
        if slug.is_empty()
            || !slug.contains('/')
            || !slug.contains('@')
            || slug.bytes().any(|c| c.is_ascii_whitespace() || c == b'"')
        {
            return Err("Invalid Lensfun lens reference".into());
        }
        return Ok(ProfileRef::Lensfun { slug });
    }
    profile_id(reference).map(|(id, acknowledged)| ProfileRef::Lcp { id, acknowledged })
}

/// `lcp1` pins both the exact document bytes and Maple's interpretation
/// version. `-ack` is a sidecar record of explicit approximation acceptance.
pub fn profile_id(reference: &str) -> Result<(&str, bool), String> {
    let (id, acknowledged) = if let Some(id) = reference.strip_prefix("lcp1:") {
        (id, false)
    } else if let Some(id) = reference.strip_prefix("lcp1-ack:") {
        (id, true)
    } else {
        return Err("Unsupported LCP reference version".into());
    };
    if id.len() != 64
        || !id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err("Invalid LCP content digest".into());
    }
    Ok((id, acknowledged))
}

fn fits(registry: &BTreeMap<String, (usize, Arc<LensProfile>)>, additional: usize) -> bool {
    registry.values().map(|(bytes, _)| bytes).sum::<usize>() + additional <= MAX_CACHE_BYTES
}

/// Whether `additional` more bytes fit the process cache. A host that keeps
/// its own copy of every profile (the Web worker's IndexedDB) clears the
/// cache and re-registers on demand rather than failing the import.
pub fn has_capacity(additional: usize) -> Result<bool, String> {
    let registry = cache().read().map_err(|_| "LCP cache lock failed")?;
    Ok(fits(&registry, additional))
}

/// Register user-owned LCP bytes in this process. Returns the canonical
/// exact-match reference and human-readable inventory for the import UI.
pub fn register(xml: &str) -> Result<serde_json::Value, String> {
    let id = blake3::hash(xml.as_bytes()).to_hex().to_string();
    let profile = Arc::new(super::parse(xml)?);
    let mut registry = cache().write().map_err(|_| "LCP cache lock failed")?;
    if !registry.contains_key(&id) {
        if !fits(&registry, xml.len()) {
            return Err(
                "LCP process cache is full; reload the app or restart the rendering worker".into(),
            );
        }
        registry.insert(id.clone(), (xml.len(), Arc::clone(&profile)));
    }
    let first = profile.samples.first().ok_or("LCP contains no samples")?;
    Ok(
        serde_json::json!({"version":1,"reference":format!("lcp1:{id}"),
        "make":first.properties.get("Make"),"camera":first.properties.get("Model"),
        "lens":first.properties.get("Lens"),"name":first.properties.get("ProfileName"),
        "sampleCount":profile.samples.len()}),
    )
}

pub fn resolve_for_raw(raw: &RawImage, reference: &str) -> Result<Option<Resolution>, String> {
    // Authored embedded corrections win even when the sidecar also names an
    // imported profile. They must never be compounded with an external warp.
    if reference.is_empty() || raw.opcode_list3.is_some() {
        return Ok(None);
    }
    let id = match parse_reference(reference)? {
        ProfileRef::Lensfun { slug } => return super::auto::resolve_slug(raw, slug).map(Some),
        ProfileRef::Lcp { id, .. } => id,
    };
    let profile = cache()
        .read()
        .map_err(|_| "LCP cache lock failed")?
        .get(id)
        .map(|(_, profile)| Arc::clone(profile))
        .ok_or(
            "The sidecar's LCP profile is not in the local cache; import the original profile",
        )?;
    let mut resolution = profile.resolve(&super::auto::query_for(raw))?;
    let area = raw
        .lens_metadata
        .active_area
        .unwrap_or(ActiveAreaRect::full(raw.width, raw.height));
    for sample in resolution
        .distortion_samples
        .iter()
        .chain(&resolution.ca_samples)
        .chain(&resolution.vignette_samples)
    {
        let properties = &profile.samples[sample.index].properties;
        if let (Ok(w), Ok(h)) = (
            super::model::number(properties, "ImageWidth", None),
            super::model::number(properties, "ImageLength", None),
        ) {
            if w <= 0.0 || h <= 0.0 || area.height == 0 {
                return Err("Invalid LCP calibration image dimensions".into());
            }
            let aspect_distance = ((w / h) / (area.width as f64 / area.height as f64) - 1.0).abs();
            if aspect_distance > 0.005 {
                resolution.approximations.push(format!(
                    "Calibration aspect differs from sensor active area by {:.2}%",
                    aspect_distance * 100.0
                ));
            }
        }
        // No `ImageWidth`/`ImageLength` on the sample is the normal Adobe
        // shape: the calibration is normalised by `SensorFormatFactor` and the
        // corrected image's own dimensions, so there is nothing to compare
        // and nothing approximate about it.
    }
    resolution.approximations.sort();
    resolution.approximations.dedup();
    Ok(Some(resolution))
}

/// Shared CPU/GPU decode entry, after demosaic and before default crop. The
/// caller handles OpcodeList3 first; the guard here independently enforces it.
pub fn apply_for_raw(
    raw: &RawImage,
    model: &AdjustmentModel,
    image: &mut Image,
    sensor_scale: f32,
) -> crate::Result<()> {
    apply_for_raw_cancellable(raw, model, image, sensor_scale, CancelToken::never())
}

/// [`apply_for_raw`] checked once per row; the caller checks the token.
pub fn apply_for_raw_cancellable(
    raw: &RawImage,
    model: &AdjustmentModel,
    image: &mut Image,
    sensor_scale: f32,
    cancel: CancelToken<'_>,
) -> crate::Result<()> {
    let full_dims = (image.width, image.height);
    apply_for_raw_window(raw, model, image, sensor_scale, ((0, 0), full_dims), cancel)
}

/// Windowed counterpart to [`apply_for_raw`] for native-detail tiles (#4729).
/// `origin` is the padded tile buffer's top-left in full demosaiced coordinates
/// (`full_dims`).
pub fn apply_for_raw_windowed(
    raw: &RawImage,
    model: &AdjustmentModel,
    image: &mut Image,
    sensor_scale: f32,
    origin: (u32, u32),
    full_dims: (u32, u32),
) -> crate::Result<()> {
    let window = (origin, full_dims);
    apply_for_raw_window(
        raw,
        model,
        image,
        sensor_scale,
        window,
        CancelToken::never(),
    )
}

fn apply_for_raw_window(
    raw: &RawImage,
    model: &AdjustmentModel,
    image: &mut Image,
    sensor_scale: f32,
    (origin, full_dims): ((u32, u32), (u32, u32)),
    cancel: CancelToken<'_>,
) -> crate::Result<()> {
    let scales = LensCorrectionScales::from_model(model);
    if scales == LensCorrectionScales::NONE {
        return Ok(());
    }
    let Some(resolution) =
        super::auto::resolve_for_model(raw, model).map_err(crate::Error::Pipeline)?
    else {
        return Ok(());
    };
    if super::auto::needs_acknowledgement(&model.lens_profile, &resolution) {
        return Err(crate::Error::Pipeline(format!(
            "LCP approximation requires acknowledgement: {}",
            resolution.approximations.join("; ")
        )));
    }
    let area = raw
        .lens_metadata
        .active_area
        .unwrap_or(ActiveAreaRect::full(raw.width, raw.height));
    let scaled = scale_active_area(area, sensor_scale, full_dims.0, full_dims.1);
    super::apply_windowed_cancellable(
        image,
        &resolution.calibration,
        scaled,
        (scales, fill_for(raw, model, &resolution, area)),
        (origin, full_dims),
        cancel,
    )
    .map_err(crate::Error::Pipeline)
}

fn fill_for(
    raw: &RawImage,
    model: &AdjustmentModel,
    resolution: &Resolution,
    area: ActiveAreaRect,
) -> Fill {
    match model.lens_frame {
        LensFrame::Recorded => Fill::NONE,
        LensFrame::Filled => Fill::for_frame(
            &resolution.calibration,
            area,
            raw.crop_rect,
            LensCorrectionScales::from_model(model),
        ),
    }
}

/// Whether [`LensFrame::Filled`] and [`LensFrame::Recorded`] frame `raw` differently.
pub fn zooms_to_fill(raw: &RawImage, model: &AdjustmentModel) -> bool {
    if !super::applies(raw, model) {
        return false;
    }
    let area = raw
        .lens_metadata
        .active_area
        .unwrap_or(ActiveAreaRect::full(raw.width, raw.height));
    let filled = AdjustmentModel {
        lens_frame: LensFrame::Filled,
        ..model.clone()
    };
    matches!(super::auto::resolve_for_model(raw, &filled), Ok(Some(resolution))
        if fill_for(raw, &filled, &resolution, area) != Fill::NONE)
}

/// Maximum source-pixel displacement in demosaiced pixels at `divisor` for the
/// active external lens profile's distortion + CA resample (#4729).
pub fn reach_for_raw(raw: &RawImage, model: &AdjustmentModel, divisor: u32) -> usize {
    let scales = LensCorrectionScales::from_model(model);
    if (scales.distortion <= 0.0 && scales.ca <= 0.0) || !super::applies(raw, model) {
        return 0;
    }
    let Ok(Some(resolution)) = super::auto::resolve_for_model(raw, model) else {
        return 0;
    };
    if super::auto::needs_acknowledgement(&model.lens_profile, &resolution) {
        return 0;
    }
    let qd = divisor.max(1);
    let area = raw
        .lens_metadata
        .active_area
        .unwrap_or(ActiveAreaRect::full(raw.width, raw.height));
    let scaled = scale_active_area(area, 1.0 / qd as f32, raw.width / qd, raw.height / qd);
    super::reach_px(
        &resolution.calibration,
        scaled,
        (scales, fill_for(raw, model, &resolution, area)),
    )
}

impl Resolution {
    pub fn metadata(&self) -> serde_json::Value {
        let samples = |entries: &[super::SampleWeight]| {
            entries.iter().map(|s| serde_json::json!({
            "index":s.index,"weight":s.weight,"focalMm":s.focal_mm,"apertureApex":s.aperture_apex,"focusM":s.focus_m,
        })).collect::<Vec<_>>()
        };
        let (source, lens, db_version) = match &self.source {
            super::Source::Lcp => ("lcp", None, None),
            super::Source::Lensfun {
                maker,
                model,
                db_version,
            } => (
                "lensfun",
                Some(format!("{maker} {model}")),
                Some(db_version.clone()),
            ),
        };
        serde_json::json!({"source":source,"lens":lens,"dbVersion":db_version,"confidence":if self.approximations.is_empty() {"in-range"} else {"approximate"},
            "hasDistortion":self.calibration.distortion.is_some(),"hasCa":self.calibration.ca.is_some(),"hasVignetting":self.calibration.vignette.is_some(),
            "approximations":self.approximations,"unsupported":self.unsupported,
            "distortion":samples(&self.distortion_samples),"ca":samples(&self.ca_samples),"vignetting":samples(&self.vignette_samples)})
    }
}
