//! The session's Wayland events, gathered into [`State`].

use waycast_core::{Position, Region, Size};
use wayland_client::protocol::{wl_buffer, wl_shm, wl_shm_pool};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1, ext_image_capture_source_v1,
    ext_output_image_capture_source_manager_v1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self, FailureReason},
    ext_image_copy_capture_manager_v1,
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};

use crate::format;
use crate::session::Constraints;

/// What the compositor said so far.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// The constraints being announced, until `done`.
    pub(crate) pending: Constraints,
    /// The last complete constraints, taken by the session.
    pub(crate) done: Option<Constraints>,
    /// The session was stopped.
    pub(crate) stopped: bool,
    /// The current frame's damage.
    pub(crate) damage: Vec<Region>,
    /// How the current frame ended.
    pub(crate) frame: Option<FrameEnd>,
}

/// How a frame ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameEnd {
    /// The buffer holds the frame.
    Ready,
    /// The compositor gave up on it.
    Failed(Option<FailureReason>),
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        match event {
            Event::BufferSize { width, height } => {
                state.pending.size = Size { width, height };
            }
            Event::ShmFormat {
                format: WEnum::Value(shm),
            } => {
                if let Some(format) = format::from_shm(shm) {
                    state.pending.shm_formats.push(format);
                }
            }
            Event::DmabufDevice { .. } => state.pending.dmabuf_device = true,
            Event::DmabufFormat { format, modifiers } => {
                state
                    .pending
                    .dmabuf_formats
                    .push((format, format::modifiers(&modifiers)));
            }
            Event::Done => state.done = Some(std::mem::take(&mut state.pending)),
            Event::Stopped => state.stopped = true,
            _ => {}
        }
    }
}

impl Dispatch<ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_frame_v1::Event;
        match event {
            Event::Damage {
                x,
                y,
                width,
                height,
            } => state.damage.push(Region {
                position: Position { x, y },
                size: Size {
                    width: width.max(0) as u32,
                    height: height.max(0) as u32,
                },
            }),
            Event::Ready => state.frame = Some(FrameEnd::Ready),
            Event::Failed { reason } => {
                state.frame = Some(FrameEnd::Failed(reason.into_result().ok()));
            }
            _ => {}
        }
    }
}

/// Objects whose events the session ignores.
macro_rules! ignore {
    ($($ty:ty),* $(,)?) => {$(
        impl Dispatch<$ty, ()> for State {
            fn event(
                _: &mut Self,
                _: &$ty,
                _: <$ty as wayland_client::Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    )*};
}

ignore!(
    ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1,
    ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
    ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
    ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    wl_buffer::WlBuffer,
);
