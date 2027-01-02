//! A session whose upload holds more than the host shows (#6936): the margin
//! the filters read around a cropped photo. The last pass of its chain writes
//! the shown pixels alone into the other ping-pong buffer, so the present, the
//! readbacks, the histogram and the scope all see exactly the shown photo.

use super::LiveSession;
use crate::context::GpuContext;
use wgpu::util::DeviceExt;

/// What a session shows of its upload.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownPart {
    pub dims: (u32, u32),
    /// Shown to buffer, row-major, in centred half-extent-normalized space.
    pub inverse: [f32; 9],
}

/// The pass and its bindings, one per direction, made once at session open.
pub(super) struct ShownPartPass {
    groups: [wgpu::BindGroup; 2],
    pub(super) dims: (u32, u32),
}

fn compile(ctx: &GpuContext) -> wgpu::ComputePipeline {
    let shader = ctx
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("live-shown-part"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shown_part.wgsl").into()),
        });
    ctx.device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("live-shown-part"),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        })
}

impl ShownPartPass {
    pub(super) fn new(
        ctx: &GpuContext,
        ping_pong: &[wgpu::Buffer; 2],
        src_dims: (u32, u32),
        part: ShownPart,
    ) -> Self {
        let pipeline = ctx.shown_part_pipeline.get_or_init(|| compile(ctx));
        let m = part.inverse;
        let dims = [part.dims.0, part.dims.1, src_dims.0, src_dims.1];
        let rows = [
            [m[0], m[1], m[2], 0.0],
            [m[3], m[4], m[5], 0.0],
            [m[6], m[7], m[8], 0.0],
        ];
        let mut params = [0u8; 64];
        params[..16].copy_from_slice(bytemuck::bytes_of(&dims));
        params[16..].copy_from_slice(bytemuck::bytes_of(&rows));
        let uniform = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("live-shown-part-params"),
                contents: &params,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let layout = pipeline.get_bind_group_layout(0);
        let groups = [0, 1].map(|src| {
            let buffers = [&uniform, &ping_pong[src], &ping_pong[1 - src]];
            let entries = [0, 1, 2].map(|i| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: buffers[i].as_entire_binding(),
            });
            ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("live-shown-part"),
                layout: &layout,
                entries: &entries,
            })
        });
        Self {
            groups,
            dims: part.dims,
        }
    }

    /// Write the shown pixels of buffer `index` into the other one, and return
    /// that one's index.
    pub(super) fn encode(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        index: usize,
    ) -> usize {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("live-shown-part"),
            timestamp_writes: None,
        });
        let pipeline = ctx.shown_part_pipeline.get();
        pass.set_pipeline(pipeline.expect("compiled at session open"));
        pass.set_bind_group(0, &self.groups[index], &[]);
        pass.dispatch_workgroups(self.dims.0.div_ceil(8), self.dims.1.div_ceil(8), 1);
        1 - index
    }
}

impl LiveSession {
    /// [`Self::new`] for an upload of `width` x `height` of which the host
    /// shows `part`. [`Self::dims`] is then the shown size.
    pub fn new_showing(
        ctx: &GpuContext,
        pixels: &[f32],
        (width, height): (u32, u32),
        part: ShownPart,
    ) -> Result<Self, String> {
        let pixel_count = |(w, h): (u32, u32)| u64::from(w) * u64::from(h);
        if pixel_count(part.dims) == 0 || pixel_count(part.dims) > pixel_count((width, height)) {
            return Err(format!(
                "LiveSession: shown part {:?} does not fit its {width}x{height} upload",
                part.dims
            ));
        }
        Self::new_inner(ctx, pixels, width, height, false, Some(part))
    }
}
