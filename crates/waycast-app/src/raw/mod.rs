//! Raw frames: each frame's pixels, rows packed, written as they are to a `Write` (a pipe).

use std::io::Write;
use std::num::NonZeroU32;
use std::os::fd::{AsFd, OwnedFd};

use waycast_core::{BufferLayout, FrameSink, GpuBackend, Pacing, Region, SinkBuffer, buffer::rows};

#[cfg(test)]
mod tests;

/// A GPU backend that has no GPU: a raw sink without one takes shared memory only.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoGpu;

impl GpuBackend for NoGpu {
    type Error = std::io::Error;

    fn read_back(
        &mut self,
        _: &waycast_core::DmabufLayout,
        _: &[std::os::fd::BorrowedFd<'_>],
        _: Option<Region>,
        _: &mut Vec<u8>,
    ) -> Result<(), std::io::Error> {
        Err(std::io::Error::other(
            "reading a dmabuf back needs a GPU backend",
        ))
    }
}

/// Writes each frame's pixels to `out`, rows packed, the region's rows only: a shm frame as
/// it is, a dmabuf read back through `G`. Paced at a constant rate.
#[derive(Debug)]
pub struct RawSink<W, G = NoGpu> {
    out: W,
    gpu: G,
    crop: Option<Region>,
    buffers: Vec<(BufferLayout, Vec<OwnedFd>)>,
    /// The last frame read, packed and cropped, so a repeat isn't read again.
    frame: Vec<u8>,
    /// The buffer `frame` was read from, until the compositor may write it again.
    read: Option<usize>,
    scratch: Vec<u8>,
    next: usize,
}

impl<W: Write> RawSink<W> {
    /// Raw frames into `out`, from shared memory only.
    pub fn new(out: W) -> Self {
        Self::with_gpu(out, NoGpu)
    }
}

impl<W: Write, G: GpuBackend> RawSink<W, G> {
    /// Raw frames into `out`, dmabufs read back through `gpu`.
    pub fn with_gpu(out: W, gpu: G) -> Self {
        Self {
            out,
            gpu,
            crop: None,
            buffers: Vec::new(),
            frame: Vec::new(),
            read: None,
            scratch: Vec::new(),
            next: 0,
        }
    }

    /// Reads buffer `index`'s frame into `self.frame`, packed and cropped.
    fn read(&mut self, index: usize) -> std::io::Result<()>
    where
        G::Error: std::fmt::Display,
    {
        let Some((layout, fds)) = self.buffers.get(index) else {
            return Err(std::io::Error::other(format!("no buffer {index}")));
        };
        match layout {
            BufferLayout::Shm(shm) => {
                self.scratch.resize(shm.len(), 0);
                let fd = fds
                    .first()
                    .ok_or_else(|| std::io::Error::other("a shm buffer without an fd"))?;
                let mut done = 0;
                while done < self.scratch.len() {
                    let n = rustix::io::pread(fd, &mut self.scratch[done..], done as u64)?;
                    if n == 0 {
                        return Err(std::io::ErrorKind::UnexpectedEof.into());
                    }
                    done += n;
                }
                let rows = rows(&self.scratch, shm, self.crop)
                    .ok_or_else(|| std::io::Error::other("the crop doesn't fit the frame"))?;
                self.frame.clear();
                for row in rows {
                    self.frame.extend_from_slice(row);
                }
            }
            BufferLayout::Dmabuf(dmabuf) => {
                let fds: Vec<_> = fds.iter().map(AsFd::as_fd).collect();
                let crop = self.crop;
                let mut frame = std::mem::take(&mut self.frame);
                let result = self.gpu.read_back(dmabuf, &fds, crop, &mut frame);
                self.frame = frame;
                result.map_err(|e| {
                    std::io::Error::other(format!("reading the dmabuf back failed: {e}"))
                })?;
            }
        }
        self.read = Some(index);
        Ok(())
    }
}

impl<W: Write, G: GpuBackend> FrameSink for RawSink<W, G>
where
    G::Error: std::fmt::Display,
{
    type Error = std::io::Error;

    fn pacing(&self) -> Pacing {
        Pacing::Constant
    }

    fn start(
        &mut self,
        _: NonZeroU32,
        crop: Option<Region>,
        buffers: &[SinkBuffer<'_>],
    ) -> std::io::Result<()> {
        self.crop = crop;
        self.buffers = buffers
            .iter()
            .map(|buffer| {
                let fds = buffer
                    .fds
                    .iter()
                    .map(|fd| fd.try_clone_to_owned())
                    .collect::<std::io::Result<_>>()?;
                Ok((buffer.layout.clone(), fds))
            })
            .collect::<std::io::Result<_>>()?;
        self.read = None;
        Ok(())
    }

    /// The buffers in turn: a frame is written out before the next capture can finish.
    fn next_buffer(&mut self) -> std::io::Result<Option<usize>> {
        if self.buffers.is_empty() {
            return Ok(None);
        }
        let index = self.next % self.buffers.len();
        self.next = index + 1;
        if self.read == Some(index) {
            // The compositor is about to write it: the frame read from it is kept.
            self.read = None;
        }
        Ok(Some(index))
    }

    /// Writes buffer `index`'s frame, read once: a repeat writes the bytes read before.
    fn frame(&mut self, index: usize, _damage: &[Region]) -> std::io::Result<()> {
        if self.read != Some(index) {
            self.read(index)?;
        }
        self.out.write_all(&self.frame)?;
        self.out.flush()
    }
}
