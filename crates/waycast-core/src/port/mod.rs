//! The ports: where frames go ([`FrameSink`]) and the GPU work a frame may need
//! ([`GpuBackend`]). `waycast-pipewire`, `waycast-egl` and `waycast-app` implement them;
//! tests use fakes.

use std::num::NonZeroU32;
use std::os::fd::BorrowedFd;

use waycapture_core::Region;

use crate::buffer::{BufferLayout, DmabufLayout};

/// One of the buffers frames are captured into: its layout and its memory's fds (one for
/// shm, one a plane for a dmabuf).
#[derive(Debug, Clone)]
pub struct SinkBuffer<'a> {
    /// How the memory is laid out.
    pub layout: &'a BufferLayout,
    /// The memory.
    pub fds: Vec<BorrowedFd<'a>>,
}

/// How a sink wants frames timed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pacing {
    /// Exactly the stream's rate, the last frame repeated while nothing changes (frames
    /// without timestamps, such as raw frames on a pipe).
    Constant,
    /// A frame when the screen changes, at most the stream's rate (frames with
    /// timestamps).
    Capped,
}

/// Where frames go.
pub trait FrameSink {
    /// Why the sink failed.
    type Error;

    /// How the sink wants frames timed.
    fn pacing(&self) -> Pacing;

    /// The stream starts: at `fps`, keeping `crop` of each frame (the whole frame without
    /// one), in `buffers`: of one kind of memory, or dmabufs then shm for the sink to use
    /// the kind its consumer takes. The fds stay open until the sink is dropped; a sink that
    /// keeps them past this call duplicates them.
    ///
    /// # Errors
    ///
    /// When the sink can't take the buffers.
    fn start(
        &mut self,
        fps: NonZeroU32,
        crop: Option<Region>,
        buffers: &[SinkBuffer<'_>],
    ) -> Result<(), Self::Error>;

    /// The most frames a second the consumer takes, once it said so: with
    /// [`Pacing::Capped`], frames come at most at this rate when it's below the stream's.
    fn max_fps(&self) -> Option<NonZeroU32> {
        None
    }

    /// The buffer to capture the next frame into, or `None` while every buffer is in use.
    ///
    /// # Errors
    ///
    /// When the sink failed.
    fn next_buffer(&mut self) -> Result<Option<usize>, Self::Error>;

    /// Buffer `index` holds a frame, changed in `damage` (buffer pixels) since the frame
    /// before. With [`Pacing::Constant`] the same buffer comes again, with no damage, for
    /// each repeat.
    ///
    /// # Errors
    ///
    /// When the frame can't go out (a closed pipe, a stopped stream).
    fn frame(&mut self, index: usize, damage: &[Region]) -> Result<(), Self::Error>;
}

/// GPU work, only for a frame that needs it.
pub trait GpuBackend {
    /// Why the GPU work failed.
    type Error;

    /// Reads `crop` (the whole buffer without one) of a dmabuf the CPU can't read as it is
    /// (tiled or compressed) into `out`, tightly packed, 4 bytes a pixel in `ABGR8888`
    /// (`rgba`) order.
    ///
    /// # Errors
    ///
    /// When the GPU can't import or read the buffer.
    fn read_back(
        &mut self,
        layout: &DmabufLayout,
        fds: &[BorrowedFd<'_>],
        crop: Option<Region>,
        out: &mut Vec<u8>,
    ) -> Result<(), Self::Error>;
}
