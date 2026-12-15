//! Double-buffered asynchronous readback of the present texture. A frame's copy
//! into staging is submitted with its develop and mapped without waiting, so the
//! next tick's develop is encoded while the previous frame is still in flight.
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

use raw_gpu::GpuContext;

use super::canvas::{Frame, FrameTimes, Request};

type Mapped = Arc<Mutex<Option<Result<(), wgpu::BufferAsyncError>>>>;

struct InFlight {
    request: Request,
    sequence: u64,
    submit_ms: f64,
    submitted: Instant,
    mapped: Mapped,
}

struct Slot {
    buffer: wgpu::Buffer,
    in_flight: Option<InFlight>,
}

pub struct Readback {
    slots: [Slot; 2],
    next: usize,
    size: (u32, u32),
    padded_row: u32,
}

/// A frame read back, with its place in submission order.
pub struct Finished {
    pub sequence: u64,
    pub frame: Frame,
}

impl Readback {
    pub fn new(ctx: &GpuContext, size: (u32, u32)) -> Self {
        let padded_row = (size.0 * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let slot = || Slot {
            buffer: ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("maple-desktop-editor-readback"),
                size: u64::from(padded_row) * u64::from(size.1),
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            in_flight: None,
        };
        Self {
            slots: [slot(), slot()],
            next: 0,
            size,
            padded_row,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn busy(&self) -> bool {
        self.slots.iter().any(|slot| slot.in_flight.is_some())
    }

    /// Copies `texture` (BGRA8, this readback's size) into the free slot and maps it.
    /// When both slots are still in flight, the older one is finished first and
    /// returned, since the copy needs its buffer.
    pub fn submit(
        &mut self,
        ctx: &GpuContext,
        texture: &wgpu::Texture,
        request: Request,
        sequence: u64,
        submit_started: Instant,
    ) -> Result<Option<Finished>, String> {
        let index = self.next;
        let displaced = if self.slots[index].in_flight.is_some() {
            self.finish_slot(ctx, index, true)?
        } else {
            None
        };
        let slot = &mut self.slots[index];
        let (width, height) = self.size;
        let mut encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("maple-desktop-editor-copy"),
            });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::ImageCopyBuffer {
                buffer: &slot.buffer,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        ctx.queue.submit(Some(encoder.finish()));
        let mapped: Mapped = Arc::default();
        let signal = mapped.clone();
        slot.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                if let Ok(mut done) = signal.lock() {
                    *done = Some(result);
                }
            });
        slot.in_flight = Some(InFlight {
            request,
            sequence,
            submit_ms: ms(submit_started),
            submitted: Instant::now(),
            mapped,
        });
        self.next = 1 - index;
        Ok(displaced)
    }

    /// The newest frame whose copy has finished, dropping older finished ones.
    pub fn finished(&mut self, ctx: &GpuContext, wait: bool) -> Result<Option<Finished>, String> {
        let _ = ctx.device.poll(if wait {
            wgpu::Maintain::Wait
        } else {
            wgpu::Maintain::Poll
        });
        let mut newest: Option<Finished> = None;
        for index in 0..self.slots.len() {
            if let Some(finished) = self.finish_slot(ctx, index, false)? {
                if newest
                    .as_ref()
                    .is_none_or(|newest| newest.sequence < finished.sequence)
                {
                    newest = Some(finished);
                }
            }
        }
        Ok(newest)
    }

    fn finish_slot(
        &mut self,
        ctx: &GpuContext,
        index: usize,
        wait: bool,
    ) -> Result<Option<Finished>, String> {
        let slot = &mut self.slots[index];
        let Some(in_flight) = slot.in_flight.as_ref() else {
            return Ok(None);
        };
        let state = || in_flight.mapped.lock().map(|done| done.clone());
        if wait {
            while state().map_err(|error| error.to_string())?.is_none() {
                let _ = ctx.device.poll(wgpu::Maintain::Wait);
            }
        }
        match state().map_err(|error| error.to_string())? {
            None => return Ok(None),
            Some(Err(error)) => {
                slot.in_flight = None;
                return Err(error.to_string());
            }
            Some(Ok(())) => {}
        }
        let in_flight = slot.in_flight.take().expect("checked above");
        let ready_ms = ms(in_flight.submitted);
        let unpad = Instant::now();
        let bgra = {
            let mapped = slot.buffer.slice(..).get_mapped_range();
            unpad_rows(&mapped, self.size, self.padded_row)
        };
        slot.buffer.unmap();
        let times = FrameTimes {
            submit_ms: in_flight.submit_ms,
            ready_ms,
            unpad_ms: ms(unpad),
        };
        Ok(Some(Finished {
            sequence: in_flight.sequence,
            frame: Frame::from_bgra(bgra, self.size, &in_flight.request, times)?,
        }))
    }
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// wgpu pads each copied row to 256 bytes; GPUI wants them packed.
pub fn unpad_rows(padded: &[u8], (width, height): (u32, u32), padded_row: u32) -> Vec<u8> {
    let row = width as usize * 4;
    if padded_row as usize == row {
        return padded[..row * height as usize].to_vec();
    }
    padded
        .chunks(padded_row as usize)
        .take(height as usize)
        .fold(
            Vec::with_capacity(row * height as usize),
            |mut packed, padded| {
                packed.extend_from_slice(&padded[..row]);
                packed
            },
        )
}

#[cfg(test)]
mod tests {
    use super::unpad_rows;

    #[test]
    fn padding_is_dropped_and_packed_rows_are_copied_whole() {
        let padded = [1, 2, 3, 4, 9, 9, 5, 6, 7, 8, 9, 9];
        assert_eq!(unpad_rows(&padded, (1, 2), 6), vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(unpad_rows(&[1, 2, 3, 4], (1, 1), 4), vec![1, 2, 3, 4]);
    }
}
