//! One run: the request from the command line, then the format line, raw frames or a
//! PipeWire stream.

use std::io::{BufWriter, Write};

#[cfg(feature = "pipewire")]
use waycast_app::FrameSink;
use waycast_app::{
    LogicalRegion, RawSink, Request, StreamParams, connect, parse_slurp_geometry,
    raw_stream_format, stream,
};

use crate::cli::Cli;
use crate::error::RunError;

#[cfg(test)]
mod tests;

/// Room for a few rows: frames go out a frame at a time, flushed after each.
const RAW_BUFFER: usize = 1 << 20;

/// The request `cli` makes. Checked before connecting.
fn request(cli: &Cli) -> Result<Request, RunError> {
    let region: Option<LogicalRegion> = cli
        .geometry
        .as_deref()
        .map(|geometry| {
            parse_slurp_geometry(geometry)
                .map_err(|e| RunError::Usage(format!("bad geometry {geometry:?}: {e}")))
        })
        .transpose()?;
    Ok(Request {
        output: cli.output.clone(),
        toplevel: cli.toplevel.clone(),
        params: StreamParams {
            fps: cli.fps,
            cursor: cli.cursor,
            region,
        },
    })
}

/// Runs `cli`, writing the format line, the node id or raw frames to `out`.
pub(crate) fn run(cli: &Cli, out: &mut impl Write) -> Result<(), RunError> {
    let request = request(cli)?;
    let mut capture = match connect() {
        Ok(capture) => capture,
        // KDE: no ext-image-copy-capture, but KWin streams to PipeWire itself.
        #[cfg(feature = "kwin")]
        Err(waycast_app::ConnectError::ProtocolNotFound(_))
            if cli.pipewire && !cli.print_format =>
        {
            return kwin(&request, out);
        }
        #[cfg(feature = "kwin")]
        Err(e @ waycast_app::ConnectError::ProtocolNotFound(_)) => {
            return Err(RunError::NoRawCapture(e));
        }
        Err(e) => return Err(e.into()),
    };
    if cli.print_format {
        let format = raw_stream_format::<std::io::Error>(&capture, &request).map_err(boxed)?;
        let line = format.line().map_err(|e| RunError::Stream(Box::new(e)))?;
        writeln!(out, "{line}")?;
        out.flush()?;
        return Ok(());
    }
    #[cfg(feature = "pipewire")]
    if cli.pipewire {
        let mut sink = Announce {
            inner: waycast_app::PipeWireSink::new(),
            out,
        };
        return stream(&mut capture, &request, &mut sink).map_err(boxed);
    }
    let out = BufWriter::with_capacity(RAW_BUFFER, out);
    let ended = match gpu(&mut capture) {
        Some(gpu) => stream(&mut capture, &request, &mut RawSink::with_gpu(out, gpu)),
        None => stream(&mut capture, &request, &mut RawSink::new(out)),
    };
    match ended {
        // The reader closed the pipe: the stream's normal end.
        Err(waycast_app::Error::Sink(e)) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        ended => ended.map_err(boxed),
    }
}

/// Has KWin stream `request`, prints the PipeWire node it names on `out` and waits until
/// KWin closes the stream (or waycast is stopped). KWin paces the stream: `--fps` is unused.
#[cfg(feature = "kwin")]
fn kwin(request: &Request, out: &mut impl Write) -> Result<(), RunError> {
    if request.toplevel.is_some() {
        return Err(RunError::Usage(
            "--toplevel needs ext-image-copy-capture, which KWin lacks".into(),
        ));
    }
    let target = match request.params.region {
        Some(region) => waycast_app::KWinTarget::Region(region.inner),
        None => waycast_app::KWinTarget::Output(request.output.clone()),
    };
    let mut stream =
        waycast_app::KWinStream::connect(&target, request.params.cursor).map_err(boxed)?;
    writeln!(out, "{}", stream.node())?;
    out.flush()?;
    stream.wait().map_err(boxed)
}

fn boxed<E: std::error::Error + Send + Sync + 'static>(e: E) -> RunError {
    RunError::Stream(Box::new(e))
}

/// The GPU to read back dmabufs with, when built with `egl` and one opens: the
/// compositor's.
#[cfg(feature = "egl")]
fn gpu(capture: &mut waycast_app::CaptureConnection) -> Option<waycast_app::EglBackend> {
    waycast_app::egl_backend(waycast_app::compositor_render_node(capture).as_deref()).ok()
}

/// The GPU to read back dmabufs with, when built with `vulkan` (and not `egl`) and one
/// opens: the compositor's.
#[cfg(all(feature = "vulkan", not(feature = "egl")))]
fn gpu(capture: &mut waycast_app::CaptureConnection) -> Option<waycast_app::VulkanBackend> {
    waycast_app::vulkan_backend(waycast_app::compositor_render_node(capture).as_deref()).ok()
}

#[cfg(not(any(feature = "egl", feature = "vulkan")))]
fn gpu(_: &mut waycast_app::CaptureConnection) -> Option<waycast_app::NoGpu> {
    None
}

/// A PipeWire sink that prints its node id on `out` once the stream is up.
#[cfg(feature = "pipewire")]
struct Announce<'a, W> {
    inner: waycast_app::PipeWireSink,
    out: &'a mut W,
}

#[cfg(feature = "pipewire")]
impl<W: Write> FrameSink for Announce<'_, W> {
    type Error = waycast_app::PipeWireError;

    fn pacing(&self) -> waycast_app::Pacing {
        self.inner.pacing()
    }

    fn start(
        &mut self,
        fps: std::num::NonZeroU32,
        crop: Option<waycast_app::Region>,
        buffers: &[waycast_app::SinkBuffer<'_>],
    ) -> Result<(), Self::Error> {
        self.inner.start(fps, crop, buffers)?;
        if let Some(id) = self.inner.node_id() {
            let _ = writeln!(self.out, "{id}").and_then(|()| self.out.flush());
        }
        Ok(())
    }

    fn max_fps(&self) -> Option<std::num::NonZeroU32> {
        self.inner.max_fps()
    }

    fn next_buffer(&mut self) -> Result<Option<usize>, Self::Error> {
        self.inner.next_buffer()
    }

    fn frame(&mut self, index: usize, damage: &[waycast_app::Region]) -> Result<(), Self::Error> {
        self.inner.frame(index, damage)
    }
}
