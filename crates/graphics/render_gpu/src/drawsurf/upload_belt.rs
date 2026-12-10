//! One staging belt for the renderer's prepare-time buffer uploads.
//!
//! `Queue::write_buffer` makes wgpu create a staging buffer per call and free
//! it after the submit that used it. On macOS each of those is a kernel round
//! trip into the GPU driver (`IOAccelResourceCreate` / `ioAccelResourceFinalize`),
//! and a heavy map makes a dozen-plus a frame: about a sixth of the render
//! thread went to creating and freeing them. The belt keeps a few mapped
//! chunks alive and reuses them, recording each upload as a buffer copy.
//!
//! Uploads made between the start of the render schedule and the end of
//! `RenderSystems::Prepare` go through the belt; its copies are submitted
//! right after Prepare, so they land before this frame's draws exactly as a
//! `write_buffer` would. Anything later (inside the render graph) falls back
//! to the queue.
use std::num::NonZeroU64;
use std::ops::RangeBounds;
use std::sync::Mutex;

use bevy::prelude::*;
use bevy::render::render_resource::Buffer;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::{Render, RenderApp, RenderSystems};

/// Bytes per belt chunk; a larger upload gets a chunk of its own size.
const CHUNK: u64 = 4 << 20;

struct Belt {
    belt: wgpu::util::StagingBelt,
    encoder: Option<wgpu::CommandEncoder>,
    /// Between the start of the frame and the flush after Prepare.
    open: bool,
}

static BELT: Mutex<Option<Belt>> = Mutex::new(None);

/// Where one upload's bytes go: the belt, or the queue's own staging when
/// the belt is closed for the frame.
pub enum UploadView {
    Belt(wgpu::BufferViewMut),
    Queue(wgpu::QueueWriteBufferView),
}

impl UploadView {
    pub fn slice<S: RangeBounds<usize>>(&mut self, bounds: S) -> wgpu::WriteOnly<'_, [u8]> {
        match self {
            Self::Belt(view) => view.slice(bounds),
            Self::Queue(view) => view.slice(bounds),
        }
    }
}

/// A view of `size` bytes that land at `offset` of `target` before this
/// frame's draws (or, if `None`, the upload did not fit the target).
pub fn upload(
    device: &RenderDevice,
    queue: &RenderQueue,
    target: &Buffer,
    offset: u64,
    size: NonZeroU64,
) -> Option<UploadView> {
    if let Ok(mut slot) = BELT.lock() {
        let belt = slot.get_or_insert_with(|| Belt {
            belt: wgpu::util::StagingBelt::new(device.wgpu_device().clone(), CHUNK),
            encoder: None,
            open: false,
        });
        if belt.open && offset.saturating_add(size.get()) <= target.size() {
            let encoder = belt.encoder.get_or_insert_with(|| {
                device
                    .wgpu_device()
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("jmod_upload_belt"),
                    })
            });
            return Some(UploadView::Belt(belt.belt.write_buffer(encoder, target, offset, size)));
        }
    }
    queue
        .write_buffer_with(target, offset, size)
        .map(UploadView::Queue)
}

/// `bytes` to `offset` of `target`, as `Queue::write_buffer` would.
pub fn write(device: &RenderDevice, queue: &RenderQueue, target: &Buffer, offset: u64, bytes: &[u8]) {
    let Some(size) = NonZeroU64::new(bytes.len() as u64) else {
        return;
    };
    if let Some(mut view) = upload(device, queue, target, offset, size) {
        view.slice(..).copy_from_slice(bytes);
    }
}

fn open_belt() {
    if let Ok(mut slot) = BELT.lock()
        && let Some(belt) = slot.as_mut()
    {
        belt.open = true;
    }
}

/// Submits the frame's belt copies ahead of the render graph, then hands the
/// chunks back for reuse once the GPU is done with them.
fn flush_belt(queue: Res<RenderQueue>) {
    let Ok(mut slot) = BELT.lock() else {
        return;
    };
    let Some(belt) = slot.as_mut() else {
        return;
    };
    belt.open = false;
    let Some(encoder) = belt.encoder.take() else {
        return;
    };
    belt.belt.finish();
    queue.submit([encoder.finish()]);
    belt.belt.recall();
}

pub(super) fn register(app: &mut App) {
    if std::env::var_os("JMOD_NO_UPLOAD_BELT").is_some() {
        return;
    }
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app.add_systems(
        Render,
        (
            (|| open_belt()).before(RenderSystems::ExtractCommands),
            flush_belt.after(RenderSystems::Prepare).before(RenderSystems::Render),
        ),
    );
}
