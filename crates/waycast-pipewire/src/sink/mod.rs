//! The frame sink: the app's side, talking to the stream's thread over channels.

use std::num::NonZeroU32;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use pipewire as pw;
use waycast_core::{BufferLayout, FrameSink, Pacing, Region, SinkBuffer};

use crate::Error;
use crate::stream::{Command, Event, Offer, Setup, run};

#[cfg(test)]
mod tests;

/// How long [`FrameSink::start`] waits for the stream to get a node id.
const START_TIMEOUT: Duration = Duration::from_secs(10);

/// Publishes frames as a PipeWire video stream whose buffers are the capture session's
/// own: dmabufs pass through untouched, shm goes out as memfd buffers. Given both, it offers
/// both, and the consumer's choice is what frames are captured into.
#[derive(Debug)]
pub struct PipeWireSink {
    remote: Option<PathBuf>,
    name: String,
    running: Option<Running>,
}

struct Running {
    commands: pw::channel::Sender<Command>,
    events: mpsc::Receiver<Event>,
    thread: Option<JoinHandle<()>>,
    node_id: u32,
    free: Vec<usize>,
    asked: bool,
    /// The most frames a second the consumer takes, once it settled on a format.
    max_fps: Option<NonZeroU32>,
    /// Whether the stream streams, as its last event said.
    streaming: bool,
}

impl Default for PipeWireSink {
    fn default() -> Self {
        Self::new()
    }
}

impl PipeWireSink {
    /// A sink on the user's PipeWire (`PIPEWIRE_REMOTE`, else `pipewire-0`), its node named
    /// `waycast`.
    pub fn new() -> Self {
        Self {
            remote: None,
            name: "waycast".into(),
            running: None,
        }
    }

    /// Connects to the PipeWire socket at `path` instead.
    #[must_use]
    pub fn with_remote(mut self, path: impl Into<PathBuf>) -> Self {
        self.remote = Some(path.into());
        self
    }

    /// Names the stream's node `name`.
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// The stream's node id, once started: what a consumer connects to.
    pub fn node_id(&self) -> Option<u32> {
        self.running.as_ref().map(|running| running.node_id)
    }

    /// Whether the stream streams (a consumer takes frames), for tests to wait on.
    #[cfg(test)]
    pub(crate) fn streaming(&mut self) -> Result<bool, Error> {
        let running = self.running()?;
        running.drain()?;
        Ok(running.streaming)
    }

    fn running(&mut self) -> Result<&mut Running, Error> {
        self.running.as_mut().ok_or(Error::NotRunning)
    }
}

impl std::fmt::Debug for Running {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Running")
            .field("node_id", &self.node_id)
            .field("free", &self.free)
            .finish_non_exhaustive()
    }
}

impl Running {
    /// Takes the thread's events: buffers coming free, failures.
    fn drain(&mut self) -> Result<(), Error> {
        loop {
            match self.events.try_recv() {
                Ok(Event::Free(index)) => {
                    self.free.push(index);
                    self.asked = false;
                }
                Ok(Event::Gone(index)) => self.free.retain(|&free| free != index),
                Ok(Event::MaxFps(max)) => self.max_fps = max,
                Ok(Event::NodeId(_)) => {}
                Ok(Event::Streaming(streaming)) => self.streaming = streaming,
                Ok(Event::Failed(e)) => return Err(Error::PipeWire(e)),
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => return Err(Error::NotRunning),
            }
        }
    }
}

impl FrameSink for PipeWireSink {
    type Error = Error;

    fn pacing(&self) -> Pacing {
        Pacing::Capped
    }

    fn start(
        &mut self,
        fps: NonZeroU32,
        crop: Option<Region>,
        buffers: &[SinkBuffer<'_>],
    ) -> Result<(), Error> {
        if buffers.is_empty() {
            return Err(Error::Buffers("no buffers".into()));
        }
        let mut offers: Vec<Offer> = Vec::new();
        for (index, buffer) in buffers.iter().enumerate() {
            let dmabuf = matches!(buffer.layout, BufferLayout::Dmabuf(_));
            match offers.last_mut() {
                Some(offer) if offer.dmabuf == dmabuf => offer.buffers.end = index + 1,
                _ => offers.push(Offer {
                    dmabuf,
                    format: buffer.layout.format().ok_or_else(|| {
                        Error::Buffers(format!("unknown pixel format in {:?}", buffer.layout))
                    })?,
                    buffers: index..index + 1,
                }),
            }
        }
        let owned = buffers
            .iter()
            .map(|buffer| {
                let fds = buffer
                    .fds
                    .iter()
                    .map(|fd| fd.try_clone_to_owned())
                    .collect::<Result<Vec<OwnedFd>, _>>()
                    .map_err(|e| Error::Fd(e.to_string()))?;
                Ok((buffer.layout.clone(), fds))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let setup = Setup {
            remote: self.remote.clone(),
            name: self.name.clone(),
            fps,
            crop,
            offers,
            buffers: owned,
        };
        let (commands, commands_rx) = pw::channel::channel();
        let (events_tx, events) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("waycast-pipewire".into())
            .spawn(move || run(setup, commands_rx, events_tx))
            .map_err(|e| Error::PipeWire(e.to_string()))?;
        let deadline = std::time::Instant::now() + START_TIMEOUT;
        let mut streaming = false;
        let node_id = loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match events.recv_timeout(left) {
                Ok(Event::NodeId(id)) => break id,
                Ok(Event::Streaming(now)) => streaming = now,
                Ok(Event::Failed(e)) => return Err(Error::PipeWire(e)),
                Ok(Event::Free(_) | Event::Gone(_) | Event::MaxFps(_)) | Err(_) => {
                    return Err(Error::PipeWire("the stream got no node id".into()));
                }
            }
        };
        self.running = Some(Running {
            commands,
            events,
            thread: Some(thread),
            node_id,
            free: Vec::new(),
            asked: false,
            max_fps: None,
            streaming,
        });
        Ok(())
    }

    fn max_fps(&self) -> Option<NonZeroU32> {
        self.running.as_ref()?.max_fps
    }

    fn next_buffer(&mut self) -> Result<Option<usize>, Error> {
        let running = self.running()?;
        running.drain()?;
        if running.free.is_empty() {
            // Buffers a consumer gave back are picked up on the stream's thread.
            if !running.asked {
                running.asked = running.commands.send(Command::Refill).is_ok();
            }
            return Ok(None);
        }
        Ok(Some(running.free.remove(0)))
    }

    /// Sends buffer `index`; the damage isn't passed on (consumers get whole frames).
    fn frame(&mut self, index: usize, _damage: &[Region]) -> Result<(), Error> {
        let running = self.running()?;
        running.drain()?;
        running
            .commands
            .send(Command::Queue(index))
            .map_err(|_| Error::NotRunning)
    }
}

impl Drop for PipeWireSink {
    fn drop(&mut self) {
        if let Some(mut running) = self.running.take() {
            let _ = running.commands.send(Command::Stop);
            if let Some(thread) = running.thread.take() {
                let _ = thread.join();
            }
        }
    }
}
