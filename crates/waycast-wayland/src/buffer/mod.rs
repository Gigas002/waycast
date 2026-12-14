//! The buffers a session captures into: shared memory in a memfd, or GPU memory.

use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

#[cfg(feature = "dmabuf")]
use waycapture_wayland::{CaptureConnection, DmabufBuffer};
use waycast_core::{BufferLayout, PixelFormat, ShmLayout, Size, format};
#[cfg(feature = "dmabuf")]
use waycast_core::{DmabufLayout, Plane};
use wayland_client::QueueHandle;
use wayland_client::protocol::{wl_buffer::WlBuffer, wl_shm::WlShm, wl_shm_pool::WlShmPool};

use crate::dispatch::State;
use crate::{Error, Result};

/// A buffer frames are captured into, with the layout a sink reads it by.
#[derive(Debug)]
pub(crate) struct Buffer {
    pub(crate) layout: BufferLayout,
    pub(crate) memory: Memory,
}

/// What holds a [`Buffer`]'s pixels.
#[derive(Debug)]
pub(crate) enum Memory {
    /// A memfd shared with the compositor.
    Shm {
        wl_buffer: WlBuffer,
        pool: WlShmPool,
        fd: OwnedFd,
    },
    /// GPU memory on the compositor's device.
    #[cfg(feature = "dmabuf")]
    Dmabuf(DmabufBuffer),
}

impl Buffer {
    /// A memfd of `size` pixels in `format`, rows without padding.
    pub(crate) fn shm(
        shm: &WlShm,
        qh: &QueueHandle<State>,
        size: Size,
        format: PixelFormat,
    ) -> Result<Self> {
        let layout = ShmLayout {
            size,
            stride: size.width * format::bytes_per_pixel(format),
            format,
        };
        let too_big = || Error::BufferTooBig(size);
        let len = i32::try_from(layout.len()).map_err(|_| too_big())?;
        let width = i32::try_from(size.width).map_err(|_| too_big())?;
        let height = i32::try_from(size.height).map_err(|_| too_big())?;
        let stride = i32::try_from(layout.stride).map_err(|_| too_big())?;
        let fd = rustix::fs::memfd_create(
            "waycast",
            rustix::fs::MemfdFlags::CLOEXEC | rustix::fs::MemfdFlags::ALLOW_SEALING,
        )
        .map_err(|e| Error::Memory(e.into()))?;
        rustix::fs::ftruncate(&fd, layout.len() as u64).map_err(|e| Error::Memory(e.into()))?;
        let pool = shm.create_pool(fd.as_fd(), len, qh, ());
        let wl_buffer = pool.create_buffer(
            0,
            width,
            height,
            stride,
            crate::format::to_shm(format),
            qh,
            (),
        );
        Ok(Self {
            layout: BufferLayout::Shm(layout),
            memory: Memory::Shm {
                wl_buffer,
                pool,
                fd,
            },
        })
    }

    /// GPU memory of `size` in `fourcc`, laid out with one of `modifiers`.
    #[cfg(feature = "dmabuf")]
    pub(crate) fn dmabuf(
        capture: &CaptureConnection,
        size: Size,
        fourcc: u32,
        modifiers: &[u64],
    ) -> Result<Self> {
        let buffer = capture
            .allocate_dmabuf_buffer(fourcc, (size.width, size.height), modifiers)
            .map_err(Error::Dmabuf)?;
        let layout = BufferLayout::Dmabuf(DmabufLayout {
            size,
            fourcc,
            modifier: buffer.modifier(),
            planes: buffer
                .planes()
                .iter()
                .map(|&(offset, stride)| Plane { offset, stride })
                .collect(),
        });
        Ok(Self {
            layout,
            memory: Memory::Dmabuf(buffer),
        })
    }

    /// The `wl_buffer` to capture into.
    pub(crate) fn wl_buffer(&self) -> &WlBuffer {
        match &self.memory {
            Memory::Shm { wl_buffer, .. } => wl_buffer,
            #[cfg(feature = "dmabuf")]
            Memory::Dmabuf(buffer) => buffer.wl_buffer(),
        }
    }

    /// The memory's fds: one for shm, one a plane for a dmabuf.
    pub(crate) fn fds(&self) -> Vec<BorrowedFd<'_>> {
        match &self.memory {
            Memory::Shm { fd, .. } => vec![fd.as_fd()],
            #[cfg(feature = "dmabuf")]
            Memory::Dmabuf(buffer) => buffer.fds().iter().map(AsFd::as_fd).collect(),
        }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        match &self.memory {
            Memory::Shm {
                wl_buffer, pool, ..
            } => {
                wl_buffer.destroy();
                pool.destroy();
            }
            // `DmabufBuffer` destroys its own `wl_buffer`.
            #[cfg(feature = "dmabuf")]
            Memory::Dmabuf(_) => {}
        }
    }
}
