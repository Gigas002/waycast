//! KWin's own screencast (`zkde_screencast_unstable_v1`, the `kwin` feature): KWin makes the
//! PipeWire stream and names its node, which is passed on as it is.

use waycapture_wayland::Output;
use waycast_core::{EmbeddedRegion, LogicalRegion, OutputInfo, Region, bounding_box};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols_plasma::screencast::v1::client::{
    zkde_screencast_stream_unstable_v1::{self, ZkdeScreencastStreamUnstableV1},
    zkde_screencast_unstable_v1::{Pointer, ZkdeScreencastUnstableV1},
};

use crate::{Error, Result};

#[cfg(test)]
mod tests;

/// The version with `stream_region`.
const REGION_VERSION: u32 = 3;

/// What KWin said of the stream.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Events {
    node: Option<u32>,
    failed: Option<String>,
    closed: bool,
}

/// What to stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KWinTarget {
    /// The output with this name; the first without one.
    Output(Option<String>),
    /// A part of the layout, in logical pixels, at the highest output scale.
    Region(Region),
}

/// A stream KWin makes, open until dropped.
#[derive(Debug)]
pub struct KWinStream {
    queue: EventQueue<Events>,
    events: Events,
    stream: ZkdeScreencastStreamUnstableV1,
    screencast: ZkdeScreencastUnstableV1,
}

/// The pointer mode for `cursor`.
pub(crate) fn pointer(cursor: bool) -> Pointer {
    if cursor {
        Pointer::Embedded
    } else {
        Pointer::Hidden
    }
}

/// The output `name` names, or the first.
pub(crate) fn pick<'a>(outputs: &'a [Output], name: Option<&str>) -> Result<&'a Output> {
    match name {
        Some(name) => outputs
            .iter()
            .find(|o| o.info.name == name)
            .ok_or_else(|| Error::NoOutput(name.to_owned())),
        None => outputs.first().ok_or(Error::NoOutput(String::new())),
    }
}

/// `region` clipped to the outputs' bounding box: KWin would stream what lies beyond every
/// output as transparent pixels (and allocate a mistyped `60000x60000`). A region spanning
/// several outputs stays one stream, as KWin makes it.
///
/// # Errors
///
/// [`Error::RegionMisses`] when it touches no output; [`Error::NoOutput`] without outputs.
pub(crate) fn clip(region: Region, outputs: &[OutputInfo]) -> Result<Region> {
    let regions: Vec<_> = outputs.iter().map(|o| o.logical_region).collect();
    let bounds = bounding_box(&regions).map_err(|_| Error::NoOutput(String::new()))?;
    let clipped = EmbeddedRegion::new(LogicalRegion { inner: region }, bounds)
        .ok_or(Error::RegionMisses)?
        .logical();
    if outputs
        .iter()
        .any(|o| EmbeddedRegion::new(clipped, o.logical_region).is_some())
    {
        Ok(clipped.inner)
    } else {
        Err(Error::RegionMisses)
    }
}

impl KWinStream {
    /// Asks KWin, over the compositor of `WAYLAND_DISPLAY`, to stream `target` (with the
    /// cursor when `cursor`), and waits until it names the stream's node.
    ///
    /// # Errors
    ///
    /// [`Error::MissingProtocol`] without `zkde_screencast_unstable_v1` (or a version with
    /// regions, for one); [`Error::NoOutput`]; [`Error::RegionMisses`] for a region on no
    /// output; [`Error::Failed`] when KWin refuses;
    /// [`Error::Stopped`] when it closes the stream at once; connection errors.
    pub fn connect(target: &KWinTarget, cursor: bool) -> Result<Self> {
        let conn = Connection::connect_to_env()
            .map_err(|e| Error::Failed(format!("no Wayland compositor: {e}")))?;
        let outputs =
            waycapture_wayland::list_outputs(&conn).map_err(|e| Error::Failed(e.to_string()))?;
        let (globals, queue) = registry_queue_init::<Events>(&conn)
            .map_err(|_| Error::MissingProtocol("wl_registry"))?;
        let qh = queue.handle();
        let screencast: ZkdeScreencastUnstableV1 = globals
            .bind(&qh, 1..=4, ())
            .map_err(|_| Error::MissingProtocol("zkde_screencast_unstable_v1"))?;
        let pointer = pointer(cursor) as u32;
        let stream = match target {
            KWinTarget::Output(name) => {
                let output = pick(&outputs, name.as_deref())?;
                screencast.stream_output(&output.wl_output, pointer, &qh, ())
            }
            KWinTarget::Region(region) => {
                if screencast.version() < REGION_VERSION {
                    return Err(Error::MissingProtocol(
                        "zkde_screencast_unstable_v1 version 3",
                    ));
                }
                let infos: Vec<_> = outputs.iter().map(|o| o.info.clone()).collect();
                let region = clip(*region, &infos)?;
                let scale = outputs.iter().map(|o| o.info.scale).max().unwrap_or(1);
                screencast.stream_region(
                    region.position.x,
                    region.position.y,
                    region.size.width,
                    region.size.height,
                    f64::from(scale),
                    pointer,
                    &qh,
                    (),
                )
            }
        };
        let mut this = Self {
            queue,
            events: Events::default(),
            stream,
            screencast,
        };
        while this.events.node.is_none() {
            this.check()?;
            this.queue.blocking_dispatch(&mut this.events)?;
        }
        Ok(this)
    }

    /// The PipeWire node of the stream.
    pub fn node(&self) -> u32 {
        self.events.node.unwrap_or_default()
    }

    /// Waits until KWin closes the stream (its output went away).
    ///
    /// # Errors
    ///
    /// [`Error::Failed`] when the stream fails; connection errors.
    pub fn wait(&mut self) -> Result<()> {
        loop {
            match self.check() {
                Err(Error::Stopped) => return Ok(()),
                other => other?,
            }
            self.queue.blocking_dispatch(&mut self.events)?;
        }
    }

    fn check(&self) -> Result<()> {
        if let Some(error) = &self.events.failed {
            return Err(Error::Failed(error.clone()));
        }
        if self.events.closed {
            return Err(Error::Stopped);
        }
        Ok(())
    }
}

impl Drop for KWinStream {
    fn drop(&mut self) {
        if !self.events.closed {
            self.stream.close();
        }
        self.screencast.destroy();
        let _ = self.queue.roundtrip(&mut self.events);
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Events {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZkdeScreencastUnstableV1, ()> for Events {
    fn event(
        _: &mut Self,
        _: &ZkdeScreencastUnstableV1,
        _: <ZkdeScreencastUnstableV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZkdeScreencastStreamUnstableV1, ()> for Events {
    fn event(
        events: &mut Self,
        _: &ZkdeScreencastStreamUnstableV1,
        event: zkde_screencast_stream_unstable_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        events.record(event);
    }
}

impl Events {
    fn record(&mut self, event: zkde_screencast_stream_unstable_v1::Event) {
        use zkde_screencast_stream_unstable_v1::Event;
        match event {
            Event::Created { node } => self.node = Some(node),
            Event::Failed { error } => self.failed = Some(error),
            Event::Closed => self.closed = true,
            _ => {}
        }
    }
}
