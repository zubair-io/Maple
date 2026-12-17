//! Resident RAW preview integration slice of #4317, shared by the Linux and GPUI desktop shells.
//! Owned by one render worker on the native UI's shared device.
use raw_core::{
    gpu_host::{
        capture::{develop_capture_prefix_rgba_cancellable, LiveCreative},
        live_profile::LiveProfile,
        prefix::pixel_prefix_matches,
    },
    types::adjustment::AdjustmentModel,
    ExifOrientation, RawImage,
};
use raw_gpu::{CancelToken, GpuContext, LiveSession, PresentGeometry, PresentTexture};

/// The resident upload is the capture decode (#5380) in sensor framing, and
/// every tick binds the decode's creative stage in place of the
/// white-balance pass.
pub struct GpuPreview {
    session: LiveSession,
    target: PresentTexture,
    prefix: AdjustmentModel,
    creative: LiveCreative,
    profile: LiveProfile,
    sampling_scale: f32,
    long_edge: u32,
    format: wgpu::TextureFormat,
    uploads: u64,
}

impl GpuPreview {
    pub fn open(
        ctx: &GpuContext,
        raw: &RawImage,
        bytes: &[u8],
        ext: &str,
        model: &AdjustmentModel,
        long_edge: u32,
    ) -> Result<Self, String> {
        Self::open_cancellable(ctx, raw, bytes, ext, model, long_edge, &CancelToken::new())?
            .ok_or_else(|| "Fresh preview unexpectedly cancelled".into())
    }

    pub fn open_cancellable(
        ctx: &GpuContext,
        raw: &RawImage,
        bytes: &[u8],
        ext: &str,
        model: &AdjustmentModel,
        long_edge: u32,
        cancel: &CancelToken,
    ) -> Result<Option<Self>, String> {
        Self::open_cancellable_presenting(
            ctx,
            raw,
            bytes,
            ext,
            model,
            long_edge,
            wgpu::TextureFormat::Rgba8Unorm,
            cancel,
        )
    }

    /// As [`Self::open_cancellable`], presenting in `format`: `Bgra8Unorm` for a
    /// consumer that uploads BGRA rows, so its readback needs no swizzle.
    #[allow(clippy::too_many_arguments)]
    pub fn open_cancellable_presenting(
        ctx: &GpuContext,
        raw: &RawImage,
        bytes: &[u8],
        ext: &str,
        model: &AdjustmentModel,
        long_edge: u32,
        format: wgpu::TextureFormat,
        cancel: &CancelToken,
    ) -> Result<Option<Self>, String> {
        let opened = Self::unreserved(ctx, raw, bytes, ext, model, long_edge, format, cancel)?;
        if let Some(preview) = &opened {
            preview.session.reserve_resume_cut(ctx);
        }
        Ok(opened)
    }

    #[allow(clippy::too_many_arguments)]
    fn unreserved(
        ctx: &GpuContext,
        raw: &RawImage,
        bytes: &[u8],
        ext: &str,
        model: &AdjustmentModel,
        long_edge: u32,
        format: wgpu::TextureFormat,
        cancel: &CancelToken,
    ) -> Result<Option<Self>, String> {
        let result = Self::prepare(ctx, raw, bytes, ext, model, long_edge, format, cancel);
        if cancel.is_cancelled() {
            return Ok(None);
        }
        result.map(Some)
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare(
        ctx: &GpuContext,
        raw: &RawImage,
        bytes: &[u8],
        ext: &str,
        model: &AdjustmentModel,
        long_edge: u32,
        format: wgpu::TextureFormat,
        cancel: &CancelToken,
    ) -> Result<Self, String> {
        if cancel.is_cancelled() {
            return Err("Preview cancelled".into());
        }
        Self::validate(model)?;
        let long_edge = long_edge
            .max(1)
            .min(ctx.device.limits().max_texture_dimension_2d);
        let capture = develop_capture_prefix_rgba_cancellable(
            raw,
            bytes,
            ext,
            model,
            long_edge,
            raw_core::CancelToken::new(cancel.flag()),
        )?;
        if cancel.is_cancelled() {
            return Err("Preview cancelled".into());
        }
        let (width, height) = (capture.width, capture.height);
        let session = LiveSession::new(ctx, &capture.rgba, width, height)?;
        let film = crate::film::resolve(&model.film_look)?;
        let target = PresentTexture::with_format(
            ctx,
            presented_dims(raw.orientation, (width, height), model),
            format,
        )?;
        let profile = LiveProfile::new(
            raw,
            bytes,
            ext,
            model,
            long_edge,
            film.as_ref().map(|film| film.lut),
            film.as_ref().map_or(0, |film| film.key),
            capture.whites_anchor_ev,
        );
        Ok(Self {
            session,
            target,
            prefix: capture.prefix_model,
            creative: capture.creative,
            profile,
            sampling_scale: capture.nr_sampling_scale,
            long_edge,
            format,
            uploads: 1,
        })
    }

    /// Edits the GPU preview cannot draw yet; they fall back per frame, not per session.
    pub fn validate(model: &AdjustmentModel) -> Result<(), String> {
        let curves = [
            &model.tone_curve_luma,
            &model.tone_curve_red,
            &model.tone_curve_green,
            &model.tone_curve_blue,
            &model.display_tone_curve_luma,
            &model.display_tone_curve_red,
            &model.display_tone_curve_green,
            &model.display_tone_curve_blue,
        ];
        if curves
            .iter()
            .any(|curve| !raw_gpu::point_curve_fits_gpu(&curve.points))
        {
            return Err(
                "An imported tone curve exceeds the GPU preview's control-point capacity".into(),
            );
        }
        crate::film::resolve(&model.film_look)?;
        Ok(())
    }

    pub fn target(&self) -> &PresentTexture {
        &self.target
    }
    /// The capture's long edge, clamped to the device's texture limit.
    pub fn long_edge(&self) -> u32 {
        self.long_edge
    }
    pub fn auto_fit(&self) -> Option<raw_core::view::auto_profile::AutoFitOutcome> {
        self.profile.auto_fit
    }
    pub fn upload_count(&self) -> u64 {
        self.uploads
    }
    pub fn pool_alloc_count(&self, ctx: &GpuContext) -> u64 {
        self.session.pool_alloc_count(ctx)
    }

    /// Returns false for a superseded render; no CPU image readback occurs.
    /// Auto-fit/noise buffers and the source-byte AE decision are retained across
    /// ticks. Curve/layer/mask storage is reused and prefix comparison borrows;
    /// the full chain still requires allocation qualification
    /// before #4317 performance acceptance.
    pub fn render(
        &mut self,
        ctx: &GpuContext,
        raw: &RawImage,
        bytes: &[u8],
        ext: &str,
        model: &AdjustmentModel,
        cancel: &CancelToken,
    ) -> Result<bool, String> {
        let Some(developed) = self.develop(ctx, raw, bytes, ext, model, cancel)? else {
            return Ok(false);
        };
        self.present_into(ctx, developed, &self.target)?;
        Ok(true)
    }

    /// Runs the chain without presenting it: `None` for a superseded render. The
    /// frame goes to [`Self::target`] or, through [`Self::present_into`], to a
    /// texture of the caller's the size of `target()`, such as one the window
    /// draws without a copy.
    pub fn develop(
        &mut self,
        ctx: &GpuContext,
        raw: &RawImage,
        bytes: &[u8],
        ext: &str,
        model: &AdjustmentModel,
        cancel: &CancelToken,
    ) -> Result<Option<Developed>, String> {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        Self::validate(model)?;
        let ae = self.profile.effective_ae(model);
        // The capture is sensor framed, so a crop or straighten only re-presents it.
        if !pixel_prefix_matches(model, &self.prefix, ae) {
            // Prepare replacement resources before dropping the last valid frame.
            let Some(replacement) = Self::unreserved(
                ctx,
                raw,
                bytes,
                ext,
                model,
                self.long_edge,
                self.format,
                cancel,
            )?
            else {
                return Ok(None);
            };
            // The replaced session's plane moves to its replacement, so a prefix drag creates none.
            if !replacement.session.adopt_resume_cut(&self.session) {
                replacement.session.reserve_resume_cut(ctx);
            }
            let uploads = self.uploads + 1;
            *self = replacement;
            self.uploads = uploads;
        }
        self.profile.update(model);
        let film = crate::film::resolve(&model.film_look)?;
        let key = film.as_ref().map_or(0, |film| film.key);
        if self.profile.inputs.film_lut_key != key {
            self.profile.inputs.film_lut_key = key;
            self.profile.inputs.film_lut_size =
                film.as_ref().map_or(0, |film| film.lut.size as u32);
            // Embedded, immutable lattices have a static lifetime. A look switch
            // updates the binding without cloning the lattice or RAW prefix.
            self.profile.inputs.film_lut_data = std::borrow::Cow::Borrowed(
                film.as_ref().map_or(&[], |film| film.lut.data.as_slice()),
            );
        }
        self.creative.apply(model, &mut self.profile.inputs)?;
        self.profile.inputs.nr_sampling_scale = self.sampling_scale;
        self.profile.inputs.target_primaries = 0; // Native UNORM texture carries sRGB display bytes.
        let Some(index) = self
            .session
            .render_chain_to_f32(ctx, &self.profile.inputs, cancel)?
        else {
            return Ok(None);
        };
        let geometry = present_geometry(raw.orientation, self.session.dims(), model);
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let dims = presented_dims(raw.orientation, self.session.dims(), model);
        if self.target.dims() != dims {
            self.target = PresentTexture::with_format(ctx, dims, self.format)?;
        }
        Ok(Some(Developed { index, geometry }))
    }

    /// Presents a [`Self::develop`]ed frame into `target`, which must be `target()`'s size.
    pub fn present_into(
        &self,
        ctx: &GpuContext,
        developed: Developed,
        target: &PresentTexture,
    ) -> Result<(), String> {
        target.present(ctx, &self.session, developed.index, developed.geometry)
    }
}

/// A chain output [`GpuPreview::develop`] left ready to present.
#[derive(Clone, Copy, Debug)]
pub struct Developed {
    index: usize,
    geometry: PresentGeometry,
}

/// The size the cropped, upright frame presents at, from the capture's sensor size.
fn presented_dims(
    orientation: ExifOrientation,
    (sensor_width, sensor_height): (u32, u32),
    model: &AdjustmentModel,
) -> (u32, u32) {
    let (width, height) = if orientation.swaps_wh() {
        (sensor_height, sensor_width)
    } else {
        (sensor_width, sensor_height)
    };
    raw_core::stages::crop::CropPresentation::new(&model.crop, width, height).dims
}

/// The display → sensor transform for the present pass. An identity
/// composition must take the shader's direct-load path: the resample arm
/// would bilinearly blend neighbours and drift from the CPU reference. A
/// resampling crop over active perspective is its own second resample, as
/// the CPU path warps and then crops (#5844).
fn present_geometry(
    orientation: ExifOrientation,
    (sensor_width, sensor_height): (u32, u32),
    model: &AdjustmentModel,
) -> PresentGeometry {
    use raw_core::stages::perspective::{aspect_ratio, Homography, Perspective};
    let (width, height) = if orientation.swaps_wh() {
        (sensor_height, sensor_width)
    } else {
        (sensor_width, sensor_height)
    };
    let crop = raw_core::stages::crop::CropPresentation::new(&model.crop, width, height);
    let perspective = Perspective::from_model(model);
    let display_to_sensor = Homography(orientation.display_to_sensor_matrix())
        .mul(&perspective.inverse_matrix(aspect_ratio(width, height)));
    if crop.resamples && !perspective.is_identity() {
        return PresentGeometry::from_stages(display_to_sensor.0, crop.inverse.0, (width, height));
    }
    let composed = display_to_sensor.mul(&crop.inverse);
    if composed == Homography::IDENTITY {
        PresentGeometry::IDENTITY
    } else {
        PresentGeometry::from_inverse(composed.0)
    }
}

#[cfg(test)]
#[path = "gpu_preview_capture_tests.rs"]
mod capture_tests;
#[cfg(test)]
#[path = "gpu_preview_geometry_tests.rs"]
mod geometry_tests;
#[cfg(test)]
mod present_geometry_tests {
    use super::*;

    #[test]
    fn an_unedited_upright_image_loads_directly_and_any_geometry_resamples() {
        let plain = AdjustmentModel::default();
        assert!(!present_geometry(ExifOrientation::Normal, (1600, 1067), &plain).is_active());
        assert!(present_geometry(ExifOrientation::Rotate180, (1600, 1067), &plain).is_active());
        let straightened = AdjustmentModel {
            crop: raw_core::types::Crop {
                angle: 3.5,
                ..raw_core::types::Crop::IDENTITY
            },
            ..AdjustmentModel::default()
        };
        assert!(present_geometry(ExifOrientation::Normal, (1600, 1067), &straightened).is_active());
    }
}
