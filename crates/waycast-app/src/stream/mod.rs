//! The session loop: frames from a capture session to a sink, paced as the sink wants.

use std::time::{Duration, Instant};

use waycast_core::{
    FrameSink, Pacer, Pacing, PixelFormat, RateLimit, Region, StreamFormat, StreamParams,
    buffer_crop, format,
};
use waycast_wayland::{
    CaptureConnection, Captured, Constraints, Output, Session, Source, TopLevel,
};

use crate::Error;

/// Buffers a raw sink alternates between: one written out while the next is captured.
const RAW_BUFFERS: usize = 2;
/// Buffers a PipeWire stream circulates.
const STREAM_BUFFERS: usize = 4;

/// What to stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The output's name (`DP-1`); the first output without one.
    pub output: Option<String>,
    /// A window's identifier (from `ext-foreign-toplevel-list`) to stream instead of an
    /// output; it takes no region.
    pub toplevel: Option<String>,
    /// The rate, cursor and region.
    pub params: StreamParams,
}

/// Connects to the compositor.
///
/// # Errors
///
/// When there is no Wayland compositor or it lacks the capture protocols.
pub fn connect() -> Result<CaptureConnection, waycast_wayland::ConnectError> {
    CaptureConnection::new()
}

fn output<E>(capture: &CaptureConnection, name: Option<&str>) -> Result<Output, Error<E>> {
    let outputs = capture.get_all_outputs();
    match name {
        Some(name) => outputs
            .iter()
            .find(|o| o.info.name == name)
            .cloned()
            .ok_or_else(|| Error::NoOutput(name.to_owned())),
        None => outputs.first().cloned().ok_or(Error::NoOutputs),
    }
}

/// The window with `identifier`.
fn toplevel<E>(capture: &CaptureConnection, identifier: &str) -> Result<TopLevel, Error<E>> {
    capture
        .get_all_toplevels()
        .iter()
        .find(|t| t.identifier == identifier)
        .cloned()
        .ok_or_else(|| Error::NoToplevel(identifier.to_owned()))
}

/// What `request` captures: a window, or an output.
enum Target {
    Output(Output),
    Toplevel(TopLevel),
}

impl Target {
    fn of<E>(capture: &CaptureConnection, request: &Request) -> Result<Self, Error<E>> {
        match &request.toplevel {
            Some(_) if request.params.region.is_some() => Err(Error::RegionOfToplevel),
            Some(identifier) => Ok(Self::Toplevel(toplevel(capture, identifier)?)),
            None => Ok(Self::Output(output(capture, request.output.as_deref())?)),
        }
    }

    fn source(&self) -> Source<'_> {
        match self {
            Self::Output(output) => Source::Output(output),
            Self::Toplevel(toplevel) => Source::Toplevel(toplevel),
        }
    }

    /// The part of each frame `request` keeps: a window is kept whole.
    fn crop<E>(
        &self,
        request: &Request,
        constraints: &Constraints,
    ) -> Result<Option<Region>, Error<E>> {
        match self {
            Self::Output(output) => crop(output, request, constraints),
            Self::Toplevel(_) => Ok(None),
        }
    }
}

/// The shm format raw frames come in: the compositor's first one ffmpeg can name.
fn raw_format(constraints: &Constraints) -> Option<PixelFormat> {
    constraints
        .shm_formats
        .iter()
        .copied()
        .find(|&f| format::ffmpeg_name(f).is_some())
}

/// The part of each frame `request` keeps, in buffer pixels.
fn crop<E>(
    output: &Output,
    request: &Request,
    constraints: &Constraints,
) -> Result<Option<Region>, Error<E>> {
    request
        .params
        .region
        .map(|region| {
            buffer_crop(&output.info, region, constraints.size)
                .ok_or_else(|| Error::RegionOutside(output.info.name.clone()))
        })
        .transpose()
}

/// What raw frames of `request` look like: the line `waycast --print-format` prints. Frames
/// a GPU reads back (no shared memory offered) are `rgba`.
///
/// # Errors
///
/// [`Error::NoOutput`] / [`Error::NoOutputs`] / [`Error::NoToplevel`];
/// [`Error::RegionOutside`] / [`Error::RegionOfToplevel`]; a session error.
pub fn raw_stream_format<E>(
    capture: &CaptureConnection,
    request: &Request,
) -> Result<StreamFormat, Error<E>> {
    let target = Target::of(capture, request)?;
    let session = Session::new(capture, target.source(), request.params.cursor)?;
    let constraints = session.constraints();
    let crop = target.crop(request, constraints)?;
    Ok(StreamFormat {
        size: crop.map_or(constraints.size, |crop| crop.size),
        format: raw_format(constraints).unwrap_or(PixelFormat::Abgr8888),
        fps: request.params.fps,
    })
}

/// Makes the session's buffers: GPU memory for a sink that takes it as it is (PipeWire),
/// with shared memory after it for a consumer that can't import it; shared memory for raw
/// frames. Each falls back to the other.
fn allocate<E>(
    capture: &mut CaptureConnection,
    session: &mut Session,
    pacing: Pacing,
) -> Result<(), Error<E>> {
    let constraints = session.constraints().clone();
    let shm = match pacing {
        Pacing::Constant => raw_format(&constraints),
        Pacing::Capped => constraints.shm_formats.first().copied(),
    };
    let count = match pacing {
        Pacing::Constant => RAW_BUFFERS,
        Pacing::Capped => STREAM_BUFFERS,
    };
    let gpu_first = pacing == Pacing::Capped || shm.is_none();
    if gpu_first && allocate_gpu(capture, session, count) {
        if pacing == Pacing::Capped
            && let Some(format) = shm
        {
            session.add_shm(format, count)?;
        }
        return Ok(());
    }
    match shm {
        Some(format) => Ok(session.allocate_shm(format, count)?),
        None => Err(Error::NoBuffers(format!(
            "no shm format waycast can name in {:?}",
            constraints.shm_formats
        ))),
    }
}

/// GPU buffers, when the compositor names its GPU and offers a dmabuf format.
#[cfg(feature = "dmabuf")]
fn allocate_gpu(capture: &mut CaptureConnection, session: &mut Session, count: usize) -> bool {
    matches!(capture.use_compositor_dmabuf(), Ok(true))
        && session.allocate_dmabuf(capture, count).is_ok()
}

#[cfg(not(feature = "dmabuf"))]
fn allocate_gpu(_: &mut CaptureConnection, _: &mut Session, _: usize) -> bool {
    false
}

/// Streams `request` into `sink` until the sink or the session fails: a raw sink (it wants
/// a constant rate) gets every frame at exactly the rate, the last one repeated while the
/// screen doesn't change; a stream (capped) gets each change, at most at the rate
/// (or the consumer's, when lower).
///
/// # Errors
///
/// [`Error::Sink`] when the sink fails (a closed pipe ends a raw stream this way); a
/// session error, such as the frame size changing.
pub fn stream<S: FrameSink>(
    capture: &mut CaptureConnection,
    request: &Request,
    sink: &mut S,
) -> Result<(), Error<S::Error>> {
    let target = Target::of(capture, request)?;
    let mut session = Session::new(capture, target.source(), request.params.cursor)?;
    let crop = target.crop(request, session.constraints())?;
    let pacing = sink.pacing();
    allocate(capture, &mut session, pacing)?;
    sink.start(request.params.fps, crop, &session.buffers())
        .map_err(Error::Sink)?;
    match pacing {
        Pacing::Constant => constant(&mut session, sink, request),
        Pacing::Capped => capped(&mut session, sink, request),
    }
}

/// Asks for the next frame in the sink's next free buffer, if there is one.
fn capture_next<S: FrameSink>(session: &mut Session, sink: &mut S) -> Result<(), Error<S::Error>> {
    if let Some(index) = sink.next_buffer().map_err(Error::Sink)? {
        session.capture(index);
    }
    Ok(())
}

fn constant<S: FrameSink>(
    session: &mut Session,
    sink: &mut S,
    request: &Request,
) -> Result<(), Error<S::Error>> {
    capture_next(session, sink)?;
    let first = loop {
        if let Some(frame) = session.next_frame(None)? {
            break frame;
        }
    };
    let mut last = first.index;
    let mut damage = first.damage;
    let mut pacer = Pacer::new(request.params.fps, Instant::now());
    capture_next(session, sink)?;
    loop {
        for _ in 0..pacer.due(Instant::now()) {
            sink.frame(last, &damage).map_err(Error::Sink)?;
            damage.clear();
        }
        if let Some(Captured {
            index,
            damage: changed,
        }) = session.next_frame(Some(pacer.next()))?
        {
            last = index;
            damage = changed;
            capture_next(session, sink)?;
        }
    }
}

fn capped<S: FrameSink>(
    session: &mut Session,
    sink: &mut S,
    request: &Request,
) -> Result<(), Error<S::Error>> {
    let fps = request.params.fps;
    let tick = Duration::from_secs(1) / fps.get();
    let mut limit = RateLimit::new(fps);
    let mut held: Option<Captured> = None;
    loop {
        let now = Instant::now();
        limit.set_fps(sink.max_fps().map_or(fps, |max| max.min(fps)));
        if let Some(frame) = held.take() {
            if limit.allow(now) {
                sink.frame(frame.index, &frame.damage)
                    .map_err(Error::Sink)?;
            } else {
                held = Some(frame);
            }
        }
        if held.is_none() && !session.capturing() {
            capture_next(session, sink)?;
        }
        let mut deadline = now + tick;
        if held.is_some()
            && let Some(next) = limit.next()
        {
            deadline = deadline.min(next);
        }
        if let Some(frame) = session.next_frame(Some(deadline))? {
            held = Some(frame);
        }
    }
}
