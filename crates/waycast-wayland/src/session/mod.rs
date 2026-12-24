//! A continuous capture session on one output or window.

use std::time::Instant;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use waycapture_wayland::{CaptureConnection, Output, TopLevel};
use waycast_core::{BufferLayout, PixelFormat, Region, SinkBuffer, Size};
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::{Connection, EventQueue};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
    ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{ExtImageCopyCaptureFrameV1, FailureReason},
    ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1,
};

use crate::buffer::Buffer;
use crate::dispatch::{FrameEnd, State};
use crate::{Error, Result};

/// The buffers the compositor accepts for the session's frames.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Constraints {
    /// A frame's size in pixels, unrotated.
    pub size: Size,
    /// The shm formats waycast knows, in the compositor's order.
    pub shm_formats: Vec<PixelFormat>,
    /// Whether the compositor named a GPU for dmabufs.
    pub dmabuf_device: bool,
    /// DRM fourccs with the modifiers the compositor accepts for each.
    pub dmabuf_formats: Vec<(u32, Vec<u64>)>,
}

/// What a session captures.
#[derive(Debug, Clone, Copy)]
pub enum Source<'a> {
    /// A whole output.
    Output(&'a Output),
    /// A window (a foreign toplevel), at its own size.
    Toplevel(&'a TopLevel),
}

/// The global that made the session's capture source.
#[derive(Debug)]
enum SourceManager {
    Output(ExtOutputImageCaptureSourceManagerV1),
    Toplevel(ExtForeignToplevelImageCaptureSourceManagerV1),
}

impl SourceManager {
    fn destroy(&self) {
        match self {
            Self::Output(manager) => manager.destroy(),
            Self::Toplevel(manager) => manager.destroy(),
        }
    }
}

/// A capture session on one output or window: the compositor's constraints, then frame
/// after frame.
#[derive(Debug)]
pub struct Session {
    conn: Connection,
    queue: EventQueue<State>,
    state: State,
    constraints: Constraints,
    manager: ExtImageCopyCaptureManagerV1,
    sources: SourceManager,
    source: ExtImageCaptureSourceV1,
    session: ExtImageCopyCaptureSessionV1,
    shm: WlShm,
    buffers: Vec<Buffer>,
    /// The frame being captured and the buffer it goes into.
    frame: Option<(ExtImageCopyCaptureFrameV1, usize)>,
}

/// A frame the compositor finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    /// The buffer that holds it.
    pub index: usize,
    /// What changed since the frame before, in buffer pixels.
    pub damage: Vec<Region>,
}

impl Session {
    /// Starts a session on `source` (with the cursor painted in when `cursor`) and waits for
    /// the compositor's buffer constraints.
    ///
    /// # Errors
    ///
    /// [`Error::MissingProtocol`] without `ext-image-copy-capture-v1` or capture sources of
    /// that kind; [`Error::Stopped`] when the compositor stops the session at once (a window
    /// that closed); a connection error.
    pub fn new(capture: &CaptureConnection, source: Source<'_>, cursor: bool) -> Result<Self> {
        let conn = capture.conn.clone();
        let queue = conn.new_event_queue::<State>();
        let qh = queue.handle();
        let manager: ExtImageCopyCaptureManagerV1 = capture
            .globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| Error::MissingProtocol("ext_image_copy_capture_manager_v1"))?;
        let bound = match source {
            Source::Output(output) => capture
                .globals
                .bind::<ExtOutputImageCaptureSourceManagerV1, _, _>(&qh, 1..=1, ())
                .map(|sources| {
                    let source = sources.create_source(&output.wl_output, &qh, ());
                    (SourceManager::Output(sources), source)
                })
                .map_err(|_| "ext_output_image_capture_source_manager_v1"),
            Source::Toplevel(toplevel) => capture
                .globals
                .bind::<ExtForeignToplevelImageCaptureSourceManagerV1, _, _>(&qh, 1..=1, ())
                .map(|sources| {
                    let source = sources.create_source(&toplevel.handle, &qh, ());
                    (SourceManager::Toplevel(sources), source)
                })
                .map_err(|_| "ext_foreign_toplevel_image_capture_source_manager_v1"),
        };
        let (sources, source) = match bound {
            Ok(bound) => bound,
            Err(global) => {
                manager.destroy();
                return Err(Error::MissingProtocol(global));
            }
        };
        let shm = capture.wl_shm().clone();
        let options = if cursor {
            Options::PaintCursors
        } else {
            Options::empty()
        };
        let session = manager.create_session(&source, options, &qh, ());
        let mut this = Self {
            conn,
            queue,
            state: State::default(),
            constraints: Constraints::default(),
            manager,
            sources,
            source,
            session,
            shm,
            buffers: Vec::new(),
            frame: None,
        };
        while this.state.done.is_none() {
            if this.state.stopped {
                return Err(Error::Stopped);
            }
            this.wait(None)?;
        }
        this.constraints = this.state.done.take().unwrap_or_default();
        Ok(this)
    }

    /// The buffers the compositor accepts.
    pub fn constraints(&self) -> &Constraints {
        &self.constraints
    }

    /// Makes `count` shared-memory buffers in `format` to capture into, replacing any
    /// buffers made before.
    ///
    /// # Errors
    ///
    /// [`Error::NoShmFormat`] when the compositor doesn't accept `format`; a memory error.
    pub fn allocate_shm(&mut self, format: PixelFormat, count: usize) -> Result<()> {
        let buffers = self.shm_buffers(format, count)?;
        self.replace_buffers(buffers);
        Ok(())
    }

    /// Makes `count` shared-memory buffers in `format` after the buffers made before, which
    /// stay: a sink offers its consumer both kinds.
    ///
    /// # Errors
    ///
    /// As [`Self::allocate_shm`]; the buffers made before stay then too.
    pub fn add_shm(&mut self, format: PixelFormat, count: usize) -> Result<()> {
        let buffers = self.shm_buffers(format, count)?;
        self.buffers.extend(buffers);
        Ok(())
    }

    fn shm_buffers(&self, format: PixelFormat, count: usize) -> Result<Vec<Buffer>> {
        if !self.constraints.shm_formats.contains(&format) {
            return Err(Error::NoShmFormat(format!("{format:?}")));
        }
        let qh = self.queue.handle();
        (0..count)
            .map(|_| Buffer::shm(&self.shm, &qh, self.constraints.size, format))
            .collect()
    }

    /// Makes `count` GPU buffers to capture into, in the first dmabuf format the compositor
    /// offers that waycast knows, replacing any buffers made before. `capture` needs a
    /// dmabuf device ([`CaptureConnection::use_compositor_dmabuf`]).
    ///
    /// # Errors
    ///
    /// [`Error::NoDmabufFormat`] when no offered format is one waycast knows;
    /// [`Error::Dmabuf`] when the memory can't be allocated.
    #[cfg(feature = "dmabuf")]
    pub fn allocate_dmabuf(&mut self, capture: &CaptureConnection, count: usize) -> Result<()> {
        let (fourcc, modifiers) = self
            .constraints
            .dmabuf_formats
            .iter()
            .find(|(fourcc, _)| waycast_core::format::from_drm_fourcc(*fourcc).is_some())
            .ok_or(Error::NoDmabufFormat)?;
        let buffers = (0..count)
            .map(|_| Buffer::dmabuf(capture, self.constraints.size, *fourcc, modifiers))
            .collect::<Result<_>>()?;
        self.replace_buffers(buffers);
        Ok(())
    }

    fn replace_buffers(&mut self, buffers: Vec<Buffer>) {
        if let Some((frame, _)) = self.frame.take() {
            frame.destroy();
        }
        self.buffers = buffers;
    }

    /// The buffers, for a sink: their layouts and fds.
    pub fn buffers(&self) -> Vec<SinkBuffer<'_>> {
        self.buffers
            .iter()
            .map(|buffer| SinkBuffer {
                layout: &buffer.layout,
                fds: buffer.fds(),
            })
            .collect()
    }

    /// How buffer `index` is laid out.
    pub fn layout(&self, index: usize) -> Option<&BufferLayout> {
        self.buffers.get(index).map(|buffer| &buffer.layout)
    }

    /// Whether a frame was asked for and hasn't come yet.
    pub fn capturing(&self) -> bool {
        self.frame.is_some()
    }

    /// Asks for the next frame in buffer `index`. The compositor sends it once the output
    /// changed: wait for it with [`Self::next_frame`]. A frame asked for before is dropped.
    ///
    /// # Panics
    ///
    /// When there is no buffer `index`.
    pub fn capture(&mut self, index: usize) {
        if let Some((frame, _)) = self.frame.take() {
            frame.destroy();
        }
        let buffer = &self.buffers[index];
        let size = buffer.layout.size();
        let frame = self.session.create_frame(&self.queue.handle(), ());
        frame.attach_buffer(buffer.wl_buffer());
        frame.damage_buffer(0, 0, size.width as i32, size.height as i32);
        frame.capture();
        self.state.damage.clear();
        self.state.frame = None;
        self.frame = Some((frame, index));
    }

    /// Waits until `deadline` (forever without one) for the frame asked for: `None` when
    /// the deadline passed first, or nothing was asked for.
    ///
    /// # Errors
    ///
    /// [`Error::SizeChanged`] when the output's size changed; [`Error::Stopped`] when the
    /// output went away; [`Error::Failed`] when the compositor gave up on the frame; a
    /// connection error.
    pub fn next_frame(&mut self, deadline: Option<Instant>) -> Result<Option<Captured>> {
        loop {
            self.check()?;
            let Some((_, index)) = &self.frame else {
                return Ok(None);
            };
            let index = *index;
            match self.state.frame.take() {
                Some(FrameEnd::Ready) => {
                    if let Some((frame, _)) = self.frame.take() {
                        frame.destroy();
                    }
                    return Ok(Some(Captured {
                        index,
                        damage: std::mem::take(&mut self.state.damage),
                    }));
                }
                Some(FrameEnd::Failed(reason)) => {
                    if let Some((frame, _)) = self.frame.take() {
                        frame.destroy();
                    }
                    // New constraints come before a buffer_constraints failure.
                    self.queue.roundtrip(&mut self.state)?;
                    self.check()?;
                    return Err(match reason {
                        Some(FailureReason::Stopped) => Error::Stopped,
                        Some(reason) => Error::Failed(format!("{reason:?}")),
                        None => Error::Failed("unknown reason".into()),
                    });
                }
                None => {}
            }
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                return Ok(None);
            }
            self.wait(deadline)?;
        }
    }

    /// Fails when the session stopped or the size changed.
    fn check(&mut self) -> Result<()> {
        if self.state.stopped {
            return Err(Error::Stopped);
        }
        if let Some(new) = self.state.done.take() {
            if new.size != self.constraints.size {
                return Err(Error::SizeChanged {
                    from: self.constraints.size,
                    to: new.size,
                });
            }
            self.constraints = new;
        }
        Ok(())
    }

    /// Dispatches the events that arrive until `deadline` (forever without one), returning
    /// after the first batch.
    pub(crate) fn wait(&mut self, deadline: Option<Instant>) -> Result<()> {
        if self.queue.dispatch_pending(&mut self.state)? > 0 {
            return Ok(());
        }
        self.conn.flush()?;
        let Some(guard) = self.queue.prepare_read() else {
            self.queue.dispatch_pending(&mut self.state)?;
            return Ok(());
        };
        let timeout = deadline.map(|deadline| {
            let left = deadline.saturating_duration_since(Instant::now());
            Timespec {
                tv_sec: left.as_secs() as _,
                tv_nsec: left.subsec_nanos().into(),
            }
        });
        let readable = {
            let fd = guard.connection_fd();
            let mut fds = [PollFd::new(&fd, PollFlags::IN)];
            match poll(&mut fds, timeout.as_ref()) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(e) => return Err(Error::Wait(e.into())),
            }
            !fds[0].revents().is_empty()
        };
        if readable {
            match guard.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(e))
                    if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
        }
        self.queue.dispatch_pending(&mut self.state)?;
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some((frame, _)) = self.frame.take() {
            frame.destroy();
        }
        self.buffers.clear();
        self.session.destroy();
        self.source.destroy();
        self.sources.destroy();
        self.manager.destroy();
        let _ = self.conn.flush();
    }
}
