//! Draws a [`GridModel`](crate::grid::GridModel)'s tiles with wgpu.

use bytemuck::Pod;
use bytemuck::Zeroable;

use crate::atlas::AtlasShape;
use crate::atlas::Slot;
use crate::atlas::Tile;
use crate::grid::TileInstance;
use crate::labels::LabelPicture;
use crate::labels::LabelShape;
use crate::marks::Mark;
use crate::marks::MARKS_SIZE;
use crate::marks::MOST_MARKS;
use crate::theme::GridColours;
use crate::wholes::Whole;
use crate::wholes::WholeShape;

const SELECTION_RING: f32 = 3.0;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Globals {
    viewport: [f32; 2],
    ring: f32,
    unused: f32,
    placeholder: [f32; 4],
    failed: [f32; 4],
    selection: [f32; 4],
    background: [f32; 4],
}

/// The texture of whole photos, made when the first one arrives.
struct WholeTexture {
    shape: Option<WholeShape>,
    texture: wgpu::Texture,
}

/// The texture of the host's labels, made when the first one arrives.
struct LabelTexture {
    shape: LabelShape,
    texture: wgpu::Texture,
}

pub struct GridRenderer {
    shape: AtlasShape,
    atlas: wgpu::Texture,
    wholes: WholeTexture,
    /// Made when the first mark arrives.
    marks: Option<wgpu::Texture>,
    labels: Option<LabelTexture>,
    nothing: wgpu::Texture,
    /// Where a photo is laid on its side; kept, so a load allocates nothing.
    turned: Vec<u8>,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    bind_group: wgpu::BindGroup,
    globals: wgpu::Buffer,
    instances: wgpu::Buffer,
    instance_capacity: usize,
    colours: GridColours,
    /// Whether the target encodes to sRGB itself.
    srgb: bool,
}

impl GridRenderer {
    /// `target` is the surface's format. When it is sRGB the atlas is too,
    /// so tile bytes pass through unchanged either way.
    #[must_use]
    pub fn new(device: &wgpu::Device, target: wgpu::TextureFormat, shape: AtlasShape) -> Self {
        let srgb = target.is_srgb();
        let atlas = Self::texture(device, "grid atlas", srgb, shape.size(), shape.layers);
        let wholes = WholeTexture {
            shape: None,
            texture: Self::texture(device, "no whole photos", srgb, (1, 1), 1),
        };
        let nothing = Self::texture(device, "no marks", srgb, (1, 1), 1);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("grid atlas sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grid globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let photos = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("grid"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: photos,
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: photos,
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: photos,
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: photos,
                    count: None,
                },
            ],
        });
        let bind_group = Self::bind_group(
            device,
            &layout,
            &globals,
            &sampler,
            [&atlas, &wholes.texture, &nothing, &nothing],
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("grid"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("generated/grid_kinds.wgsl"),
                    include_str!("grid.wgsl")
                )
                .into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("grid"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Uint32, 3 => Uint32, 4 => Uint32, 5 => Float32,
            6 => Float32x3, 7 => Uint32
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("grid"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TileInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let instance_capacity = 256;
        Self {
            shape,
            atlas,
            wholes,
            marks: None,
            labels: None,
            nothing,
            turned: Vec::new(),
            pipeline,
            layout,
            sampler,
            bind_group,
            globals,
            instances: Self::instance_buffer(device, instance_capacity),
            instance_capacity,
            colours: Self::encoded(GridColours::dark(), srgb),
            srgb,
        }
    }

    fn texture(
        device: &wgpu::Device,
        label: &str,
        srgb: bool,
        (width, height): (u32, u32),
        layers: u32,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: if srgb {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    fn bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals: &wgpu::Buffer,
        sampler: &wgpu::Sampler,
        [atlas, wholes, marks, labels]: [&wgpu::Texture; 4],
    ) -> wgpu::BindGroup {
        let array = wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        };
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("grid"),
            layout,
            entries: &[
                entry(0, globals.as_entire_binding()),
                entry(
                    1,
                    wgpu::BindingResource::TextureView(&atlas.create_view(&array)),
                ),
                entry(2, wgpu::BindingResource::Sampler(sampler)),
                entry(
                    3,
                    wgpu::BindingResource::TextureView(&wholes.create_view(&array)),
                ),
                entry(
                    4,
                    wgpu::BindingResource::TextureView(&marks.create_view(&array)),
                ),
                entry(
                    5,
                    wgpu::BindingResource::TextureView(&labels.create_view(&array)),
                ),
            ],
        })
    }

    /// The colours to draw with from the next frame on; dark until set.
    pub fn set_colours(&mut self, colours: GridColours) {
        self.colours = Self::encoded(colours, self.srgb);
    }

    fn encoded(colours: GridColours, srgb: bool) -> GridColours {
        if srgb {
            colours.linear()
        } else {
            colours
        }
    }

    fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grid tiles"),
            size: (capacity * std::mem::size_of::<TileInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn rebind(&mut self, device: &wgpu::Device) {
        self.bind_group = Self::bind_group(
            device,
            &self.layout,
            &self.globals,
            &self.sampler,
            [
                &self.atlas,
                &self.wholes.texture,
                self.marks.as_ref().unwrap_or(&self.nothing),
                self.labels
                    .as_ref()
                    .map_or(&self.nothing, |labels| &labels.texture),
            ],
        );
    }

    /// Makes room for the layers that [`GridModel::grow`](crate::grid::GridModel::grow)
    /// added; the tiles keep their places.
    pub fn grow(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, shape: AtlasShape) {
        let atlas = Self::texture(device, "grid atlas", self.srgb, shape.size(), shape.layers);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_texture(
            self.atlas.as_image_copy(),
            atlas.as_image_copy(),
            self.atlas.size(),
        );
        queue.submit(Some(encoder.finish()));
        self.atlas = atlas;
        self.shape = shape;
        self.rebind(device);
    }

    /// Writes one square tile's RGBA8 pixels (`cell` × `cell`) into its slot.
    /// Returns false when `rgba` is the wrong size.
    pub fn upload(&self, queue: &wgpu::Queue, slot: Slot, rgba: &[u8]) -> bool {
        if rgba.len() != self.shape.cell_bytes() {
            return false;
        }
        let size = (self.shape.cell, self.shape.cell_height);
        Self::write(queue, &self.atlas, self.origin(slot), size, rgba);
        true
    }

    fn origin(&self, slot: Slot) -> wgpu::Origin3d {
        let (x, y) = self.shape.origin(slot);
        wgpu::Origin3d {
            x,
            y,
            z: slot.layer,
        }
    }

    /// Writes a whole photo's RGBA8 pixels where the model's `deliver_photo`
    /// said. Returns false when `rgba` is the wrong size.
    pub fn upload_photo(&mut self, queue: &wgpu::Queue, tile: Tile, rgba: &[u8]) -> bool {
        let (width, height) = (tile.width as usize, tile.height as usize);
        if !self.shape.fits(tile.width, tile.height) || rgba.len() != width * height * 4 {
            return false;
        }
        let origin = self.origin(tile.slot);
        if tile.is_turned() {
            self.turned.clear();
            self.turned.extend((0..width).flat_map(|x| {
                (0..height).flat_map(move |y| {
                    let at = (y * width + x) * 4;
                    [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
                })
            }));
            let size = (tile.height, tile.width);
            Self::write(queue, &self.atlas, origin, size, &self.turned);
        } else {
            Self::write(queue, &self.atlas, origin, (tile.width, tile.height), rgba);
        }
        true
    }

    /// Writes the picture of mark `number`, as RGBA8 with the colour already
    /// multiplied by its alpha. Returns false when `rgba` is the wrong size or
    /// the model's `set_mark` would refuse it.
    pub fn upload_mark(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        number: u32,
        mark: Mark,
        rgba: &[u8],
    ) -> bool {
        let bytes = mark.width as usize * mark.height as usize * 4;
        if !(1..=MOST_MARKS).contains(&number) || !mark.fits() || rgba.len() != bytes {
            return false;
        }
        if self.marks.is_none() {
            self.marks = Some(Self::texture(device, "marks", self.srgb, MARKS_SIZE, 1));
            self.rebind(device);
        }
        let (x, y) = Mark::origin(number);
        let origin = wgpu::Origin3d { x, y, z: 0 };
        if let Some(marks) = &self.marks {
            Self::write(queue, marks, origin, (mark.width, mark.height), rgba);
        }
        true
    }

    /// Writes a label's picture, as RGBA8 with the colour already multiplied
    /// by its alpha. `shape` is the model's `label_shape`, and `picture` what
    /// its `deliver_label` returned. Returns false when `rgba` is the wrong
    /// size.
    pub fn upload_label(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shape: LabelShape,
        picture: LabelPicture,
        rgba: &[u8],
    ) -> bool {
        let size = (picture.width, picture.height);
        if rgba.len() != size.0 as usize * size.1 as usize * 4 {
            return false;
        }
        if self.labels.as_ref().map(|labels| labels.shape) != Some(shape) {
            let side = (shape.width, shape.height);
            self.labels = Some(LabelTexture {
                shape,
                texture: Self::texture(device, "labels", self.srgb, side, shape.layers),
            });
            self.rebind(device);
        }
        let origin = wgpu::Origin3d {
            x: 0,
            y: 0,
            z: picture.layer,
        };
        if let Some(labels) = &self.labels {
            Self::write(queue, &labels.texture, origin, size, rgba);
        }
        true
    }

    /// Writes a whole photo's RGBA8 pixels into its layer. `shape` is the
    /// model's, and `whole` what its `deliver_whole` returned. Returns false
    /// when `rgba` is the wrong size.
    pub fn upload_whole(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shape: WholeShape,
        whole: Whole,
        rgba: &[u8],
    ) -> bool {
        let size = (whole.width, whole.height);
        if rgba.len() != size.0 as usize * size.1 as usize * 4 || !shape.fits(size.0, size.1) {
            return false;
        }
        if self.wholes.shape != Some(shape) {
            self.wholes = WholeTexture {
                shape: Some(shape),
                texture: Self::texture(
                    device,
                    "whole photos",
                    self.srgb,
                    (shape.side, shape.side),
                    shape.layers,
                ),
            };
            self.rebind(device);
        }
        let origin = wgpu::Origin3d {
            x: 0,
            y: 0,
            z: whole.layer,
        };
        Self::write(queue, &self.wholes.texture, origin, size, rgba);
        true
    }

    fn write(
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        origin: wgpu::Origin3d,
        (width, height): (u32, u32),
        rgba: &[u8],
    ) {
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture,
                mip_level: 0,
                origin,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        size: (u32, u32),
        scale: f32,
        tiles: &[TileInstance],
    ) {
        let globals = Globals {
            viewport: [size.0 as f32, size.1 as f32],
            ring: SELECTION_RING * scale,
            unused: 0.0,
            placeholder: self.colours.placeholder,
            failed: self.colours.failed,
            selection: self.colours.selection,
            background: self.colours.background,
        };
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        if tiles.len() > self.instance_capacity {
            self.instance_capacity = tiles.len().next_power_of_two();
            self.instances = Self::instance_buffer(device, self.instance_capacity);
        }
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(tiles));
        let [r, g, b, a] = self.colours.background;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("grid"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("grid"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(r * a),
                            g: f64::from(g * a),
                            b: f64::from(b * a),
                            a: f64::from(a),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if !tiles.is_empty() {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                pass.draw(0..6, 0..tiles.len() as u32);
            }
        }
        queue.submit(Some(encoder.finish()));
    }
}
