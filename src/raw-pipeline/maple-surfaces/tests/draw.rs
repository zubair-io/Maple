//! What the shader really draws. Needs a GPU, or Mesa's lavapipe:
//! `cargo test -p maple-surfaces --test draw -- --ignored`

use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::Context;
use std::task::Poll;
use std::task::Wake;
use std::task::Waker;

use maple_surfaces::atlas::AtlasShape;
use maple_surfaces::grid::GridModel;
use maple_surfaces::labels::Label;
use maple_surfaces::layout::Spacing;
use maple_surfaces::marks::Mark;
use maple_surfaces::marks::TileLook;
use maple_surfaces::places::Places;
use maple_surfaces::render::GridRenderer;
use maple_surfaces::zoom::Rect;

const SIZE: (u32, u32) = (256, 200);
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

struct Idle;

impl Wake for Idle {
    fn wake(self: Arc<Self>) {}
}

fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Idle));
    let mut context = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

/// Top left red, top right green, bottom left blue, bottom right white.
fn quarters(width: u32, height: u32) -> Vec<u8> {
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x < width / 2, y < height / 2)))
        .flat_map(|(is_left, is_top)| match (is_left, is_top) {
            (true, true) => RED,
            (false, true) => GREEN,
            (true, false) => BLUE,
            (false, false) => WHITE,
        })
        .collect()
}

fn draw(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut GridRenderer,
    model: &GridModel,
) -> impl Fn(u32, u32) -> [u8; 4] {
    let extent = wgpu::Extent3d {
        width: SIZE.0,
        height: SIZE.1,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mut tiles = Vec::new();
    model.fill_instances(&mut tiles);
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    renderer.draw(device, queue, &view, SIZE, model.scale(), &tiles);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(SIZE.0 * SIZE.1 * 4),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::ImageCopyBuffer {
            buffer: &buffer,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(SIZE.0 * 4),
                rows_per_image: None,
            },
        },
        extent,
    );
    queue.submit(Some(encoder.finish()));
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::Maintain::Wait);
    let bytes = buffer.slice(..).get_mapped_range().to_vec();
    move |x, y| {
        let at = ((y * SIZE.0 + x) * 4) as usize;
        [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
    }
}

#[test]
#[ignore = "needs a GPU adapter"]
fn photos_marks_and_frames_reach_the_screen_the_right_way_round() {
    let instance = wgpu::Instance::default();
    let adapter = wait(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).unwrap();
    let (device, queue) =
        wait(adapter.request_device(&wgpu::DeviceDescriptor::default(), None)).unwrap();
    let shape = AtlasShape::photos(40, 2048, 4);
    let mut renderer = GridRenderer::new(&device, wgpu::TextureFormat::Rgba8Unorm, shape);
    let mut model = GridModel::new(shape);
    model.set_viewport(SIZE.0 as f32, SIZE.1 as f32, 1.0);
    model.set_spacing(Spacing {
        columns: None,
        gap: 4.0,
        padding: 0.0,
        radius: 0.0,
    });
    let rect = |x, width| Rect {
        x,
        y: 20.0,
        width,
        height: 90.0,
    };
    let places = Places::new(vec![rect(0.0, 136.0), rect(140.0, 60.0)], 200.0).unwrap();
    model.arrange(places, &[]);
    for (id, width, height) in [(0, 480, 320), (1, 212, 320)] {
        let tile = model.deliver_photo(id, width, height, true).unwrap();
        assert!(renderer.upload_photo(&queue, tile, &quarters(width, height)));
    }
    let grown = shape.grown(shape.capacity() + 1, 256).unwrap();
    renderer.grow(&device, &queue, grown);
    let pixel = draw(&device, &queue, &mut renderer, &model);
    for left in [0, 140] {
        let width = if left == 0 { 136 } else { 60 };
        let (right, top, bottom) = (left + width - 6, 26, 104);
        let corners = [
            (left + 6, top),
            (right, top),
            (left + 6, bottom),
            (right, bottom),
        ];
        assert_eq!(
            corners.map(|(x, y)| pixel(x, y)),
            [RED, GREEN, BLUE, WHITE],
            "at {left}"
        );
    }
    let ground = pixel(138, 50);
    assert_eq!((pixel(50, 10), pixel(250, 190)), (ground, ground));

    let mark = Mark {
        width: 20,
        height: 20,
    };
    let half_white: Vec<u8> = [128; 20 * 20 * 4].to_vec();
    assert!(model.set_mark(7, mark));
    assert!(renderer.upload_mark(&device, &queue, 7, mark, &half_white));
    model.set_frame_inset(8.0);
    model.set_look(
        0,
        TileLook {
            marks: [0, 7, 0, 0],
            opacity: 1.0,
            is_framed: true,
        },
    );
    model.set_look(
        1,
        TileLook {
            opacity: 0.0,
            ..TileLook::PLAIN
        },
    );
    let pixel = draw(&device, &queue, &mut renderer, &model);
    assert_ne!(pixel(1, 60), ground, "the frame");
    assert_eq!(pixel(5, 60), ground, "between the frame and the photo");
    assert_eq!(pixel(20, 40), RED);
    assert_eq!(pixel(170, 60), ground, "a hidden photo");
    let [r, g, b, _] = pixel(125, 35);
    assert!(
        g > 250 && (126..=130).contains(&r) && (126..=130).contains(&b),
        "{r} {g} {b}"
    );

    let label = Label {
        key: 1,
        rect: Rect {
            x: 150.0,
            y: 130.0,
            width: 60.0,
            height: 40.0,
        },
    };
    assert!(model.set_labels(vec![label]));
    let id = model.next_label(true).unwrap();
    let picture = model.deliver_label(id, 60, 40).unwrap();
    let shape = model.label_shape().unwrap();
    assert!(renderer.upload_label(&device, &queue, shape, picture, &quarters(60, 40)));
    let pixel = draw(&device, &queue, &mut renderer, &model);
    assert_eq!(pixel(150, 130), RED);
    assert_eq!(pixel(209, 130), GREEN);
    assert_eq!(pixel(150, 169), BLUE);
    assert_eq!(pixel(209, 169), WHITE);
    assert_eq!(pixel(210, 150), ground, "beside the label");

    model.set_zoom(5.0);
    model.set_look(0, TileLook::PLAIN);
    model.set_look(1, TileLook::PLAIN);
    let pixel = draw(&device, &queue, &mut renderer, &model);
    let (one, _) = (model.rect(0).unwrap(), model.rect(1).unwrap());
    let at = |id: u32, x: f32, y: f32| {
        let rect = model.rect(id).unwrap();
        pixel(
            (rect.x + rect.width * x) as u32,
            (rect.y + rect.height * y) as u32,
        )
    };
    assert_eq!(one.width, one.height);
    for id in 0..2 {
        assert_eq!(at(id, 0.2, 0.2), RED);
        assert_eq!(at(id, 0.8, 0.2), GREEN);
        assert_eq!(at(id, 0.2, 0.8), BLUE);
    }
}
