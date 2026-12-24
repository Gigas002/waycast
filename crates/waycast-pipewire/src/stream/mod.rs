//! The stream's thread: it owns PipeWire's main loop, the stream and the buffers' fds, and
//! talks to [`crate::PipeWireSink`] over channels.

use std::cell::RefCell;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::ops::Range;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;

use pipewire::{
    self as pw,
    properties::properties,
    spa::{self, pod::Pod, sys as spa_sys, utils::Direction},
    stream::{StreamFlags, StreamRc, StreamState},
    sys as pw_sys,
};
use waycast_core::{BufferLayout, PixelFormat, Region};

use crate::params;

/// A format to offer, and the session buffers that carry it.
pub(crate) struct Offer {
    /// Whether the buffers are dmabufs (shm otherwise).
    pub(crate) dmabuf: bool,
    /// Their pixel format.
    pub(crate) format: PixelFormat,
    /// Their indices.
    pub(crate) buffers: Range<usize>,
}

/// What the stream needs to start.
pub(crate) struct Setup {
    /// The PipeWire socket; the user's without one.
    pub(crate) remote: Option<PathBuf>,
    /// The node's name.
    pub(crate) name: String,
    /// The highest frame rate.
    pub(crate) fps: NonZeroU32,
    /// The part of each frame to show, as crop meta.
    pub(crate) crop: Option<Region>,
    /// The formats to offer, the preferred one first.
    pub(crate) offers: Vec<Offer>,
    /// The capture session's buffers and their fds, duplicated for this thread.
    pub(crate) buffers: Vec<(BufferLayout, Vec<OwnedFd>)>,
}

/// From the sink to the thread.
#[derive(Debug)]
pub(crate) enum Command {
    /// Buffer `index` holds a frame: send it on the next graph cycle.
    Queue(usize),
    /// Look for buffers a consumer gave back.
    Refill,
    /// Stop the stream and the thread.
    Stop,
}

/// From the thread to the sink.
#[derive(Debug)]
pub(crate) enum Event {
    /// The stream is connected, as this node.
    NodeId(u32),
    /// Buffer `index` is free to capture into.
    Free(usize),
    /// Buffer `index` left the stream (a new format was settled): not free any more.
    Gone(usize),
    /// The stream started (`true`) or stopped streaming: consumers take frames only while
    /// it streams.
    Streaming(bool),
    /// The most frames a second the format the consumer settled on allows.
    MaxFps(Option<NonZeroU32>),
    /// The stream failed.
    Failed(String),
}

/// What the stream's callbacks share.
struct Shared {
    setup: Setup,
    events: mpsc::Sender<Event>,
    /// The session buffers of the format the consumer settled on.
    active: Range<usize>,
    /// The next of `active` to hand to a PipeWire buffer being added.
    next: usize,
    /// PipeWire buffers dequeued (handed to the sink as free, or `kept`), by session
    /// buffer.
    held: HashMap<usize, *mut pw_sys::pw_buffer>,
    sent_node_id: bool,
    /// The buffer to send when the graph runs next.
    pending: Option<usize>,
    /// Whether the stream streams: a frame queued into a paused graph is lost, so it
    /// waits in `pending` until then.
    streaming: bool,
    /// The session buffer of the newest frame sent.
    last: Option<usize>,
    /// `last`'s buffer, given back by the graph and kept from the sink: a still screen sends
    /// no other frame, so it goes again when the stream restarts.
    kept: Option<usize>,
    /// The stream restarted since `last` went out: the graph may have dropped it (it
    /// pauses and restarts as a consumer links), so it goes again once `kept`.
    resend: bool,
}

impl Shared {
    /// Whether the graph should run: a new frame waits, or the stream restarted after one
    /// went out. A driver's graph runs only when it triggers it, so a frame the restart
    /// left in flight goes on, or comes back to go again, only on a run.
    fn has_frame(&self) -> bool {
        self.pending.is_some() || self.resend
    }

    /// Switches to the session buffers of the format settled on, forgetting the frames in
    /// others: they can't go out in this format.
    fn activate(&mut self, buffers: Range<usize>) {
        self.pending = self.pending.filter(|index| buffers.contains(index));
        self.last = self.last.filter(|index| buffers.contains(index));
        self.resend &= self.last.is_some();
        self.active = buffers;
        self.next = 0;
    }

    /// The frame to send now the graph runs, if it streams.
    fn next_frame(&mut self) -> Option<usize> {
        if !self.streaming {
            return None;
        }
        self.pending.take().or(self.kept.filter(|_| self.resend))
    }
}

/// Runs the stream until [`Command::Stop`]; failures go to `events`.
pub(crate) fn run(
    setup: Setup,
    commands: pw::channel::Receiver<Command>,
    events: mpsc::Sender<Event>,
) {
    if let Err(e) = stream(setup, commands, events.clone()) {
        let _ = events.send(Event::Failed(e.to_string()));
    }
}

fn stream(
    setup: Setup,
    commands: pw::channel::Receiver<Command>,
    events: mpsc::Sender<Event>,
) -> Result<(), pw::Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = match &setup.remote {
        Some(path) => context.connect_rc(Some(properties! {
            *pw::keys::REMOTE_NAME => path.to_string_lossy().into_owned(),
        }))?,
        None => context.connect_rc(None)?,
    };
    let stream = StreamRc::new(
        core,
        &setup.name,
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
            *pw::keys::NODE_NAME => setup.name.clone(),
        },
    )?;
    let format_pods: Vec<Vec<u8>> = setup
        .offers
        .iter()
        .filter_map(|offer| {
            let (layout, _) = setup.buffers.get(offer.buffers.start)?;
            Some(params::format(layout, offer.format, setup.fps))
        })
        .collect();
    let header_pod = params::meta(
        spa_sys::SPA_META_Header,
        std::mem::size_of::<spa_sys::spa_meta_header>(),
    );
    let crop_pod = params::meta(
        spa_sys::SPA_META_VideoCrop,
        std::mem::size_of::<spa_sys::spa_meta_region>(),
    );
    let shared = Rc::new(RefCell::new(Shared {
        setup,
        events,
        active: 0..0,
        next: 0,
        held: HashMap::new(),
        sent_node_id: false,
        pending: None,
        streaming: false,
        last: None,
        kept: None,
        resend: false,
    }));

    let _listener = stream
        .add_local_listener::<()>()
        .state_changed({
            let shared = Rc::clone(&shared);
            move |stream, _, _, new| {
                let streaming = matches!(new, StreamState::Streaming);
                {
                    let mut shared = shared.borrow_mut();
                    if streaming && !shared.streaming && shared.last.is_some() {
                        shared.resend = true;
                    }
                    shared.streaming = streaming;
                    match new {
                        StreamState::Error(e) => {
                            let _ = shared.events.send(Event::Failed(e));
                        }
                        StreamState::Paused | StreamState::Streaming if !shared.sent_node_id => {
                            shared.sent_node_id = true;
                            let _ = shared.events.send(Event::NodeId(stream.node_id()));
                        }
                        _ => {}
                    }
                    let _ = shared.events.send(Event::Streaming(streaming));
                }
                if streaming {
                    refill(stream, &shared);
                    if shared.borrow().has_frame() {
                        let _ = stream.trigger_process();
                    }
                }
            }
        })
        .param_changed({
            let shared = Rc::clone(&shared);
            move |stream, _, id, param| {
                let Some(param) = param else {
                    return;
                };
                if id != spa::param::ParamType::Format.as_raw() {
                    return;
                }
                let dmabuf = params::is_dmabuf(param);
                let buffers_pod = {
                    let mut shared = shared.borrow_mut();
                    let setup = &shared.setup;
                    let Some(offer) = setup.offers.iter().find(|offer| offer.dmabuf == dmabuf)
                    else {
                        return;
                    };
                    let buffers = offer.buffers.clone();
                    let Some((layout, _)) = setup.buffers.get(buffers.start) else {
                        return;
                    };
                    let pod = params::buffers(layout, buffers.len());
                    shared.activate(buffers);
                    let _ = shared.events.send(Event::MaxFps(params::max_fps(param)));
                    pod
                };
                let mut pods: Vec<&Pod> = [&buffers_pod, &header_pod, &crop_pod]
                    .into_iter()
                    .filter_map(|bytes| Pod::from_bytes(bytes))
                    .collect();
                let _ = stream.update_params(&mut pods);
            }
        })
        .add_buffer({
            let shared = Rc::clone(&shared);
            move |_, _, buffer| add_buffer(&mut shared.borrow_mut(), buffer)
        })
        .remove_buffer({
            let shared = Rc::clone(&shared);
            move |_, _, buffer| {
                let mut shared = shared.borrow_mut();
                shared.held.retain(|_, held| *held != buffer);
                #[allow(unsafe_code)]
                // SAFETY: PipeWire calls `remove_buffer` with a live `pw_buffer`;
                // `user_data` is what `add_buffer` stored, or null.
                let index = unsafe { (*buffer).user_data as usize };
                if let Some(index) = index.checked_sub(1) {
                    let _ = shared.events.send(Event::Gone(index));
                }
                if shared
                    .kept
                    .is_some_and(|kept| !shared.held.contains_key(&kept))
                {
                    shared.kept = None;
                }
                // Buffers are added again from the first after a renegotiation.
                shared.next = 0;
            }
        })
        .process({
            let shared = Rc::clone(&shared);
            move |stream, _| {
                // A driver sends buffers from its process callback, which the trigger runs.
                let pending = shared.borrow_mut().next_frame();
                if let Some(index) = pending {
                    queue(stream, &shared, index);
                }
                refill(stream, &shared);
            }
        })
        .register()?;

    let mut formats: Vec<&Pod> = format_pods
        .iter()
        .filter_map(|bytes| Pod::from_bytes(bytes))
        .collect();
    if formats.is_empty() {
        return Err(pw::Error::CreationFailed);
    }
    stream.connect(
        Direction::Output,
        None,
        StreamFlags::DRIVER | StreamFlags::ALLOC_BUFFERS,
        &mut formats,
    )?;

    let _commands = commands.attach(mainloop.loop_(), {
        let stream = stream.clone();
        let mainloop = mainloop.clone();
        let shared = Rc::clone(&shared);
        move |command| match command {
            Command::Queue(index) => {
                {
                    let mut shared = shared.borrow_mut();
                    // Captured for a format the consumer has left since.
                    if !shared.active.contains(&index) {
                        return;
                    }
                    // A newer frame replaces one the graph hasn't taken yet; the older
                    // buffer is free again.
                    if let Some(older) = shared.pending.replace(index) {
                        let _ = shared.events.send(Event::Free(older));
                    }
                }
                if shared.borrow().streaming {
                    let _ = stream.trigger_process();
                }
            }
            Command::Refill => refill(&stream, &shared),
            Command::Stop => mainloop.quit(),
        }
    });
    mainloop.run();
    let _ = stream.disconnect();
    Ok(())
}

/// Hands the next session buffer's memory to a PipeWire buffer being added.
fn add_buffer(shared: &mut Shared, buffer: *mut pw_sys::pw_buffer) {
    let index = shared.active.start + shared.next;
    if !shared.active.contains(&index) {
        return;
    }
    shared.next += 1;
    let Some((layout, fds)) = shared.setup.buffers.get(index) else {
        return;
    };
    #[allow(unsafe_code)]
    // SAFETY: PipeWire calls `add_buffer` with a live `pw_buffer` whose `spa_buffer` has
    // `n_datas` datas, each with a chunk, as the buffers param asked for (`blocks`). The
    // fds stay open in `shared` for as long as the stream runs.
    unsafe {
        (*buffer).user_data = (index + 1) as *mut std::ffi::c_void;
        let spa_buffer = (*buffer).buffer;
        let datas =
            std::slice::from_raw_parts_mut((*spa_buffer).datas, (*spa_buffer).n_datas as usize);
        for (plane, data) in datas.iter_mut().enumerate() {
            let Some(fd) = fds.get(plane).or(fds.first()) else {
                continue;
            };
            let (data_type, offset, stride, size) = match layout {
                BufferLayout::Shm(shm) => (
                    spa_sys::SPA_DATA_MemFd,
                    0,
                    shm.stride,
                    u32::try_from(shm.len()).unwrap_or(u32::MAX),
                ),
                BufferLayout::Dmabuf(dmabuf) => {
                    let (offset, stride) = dmabuf
                        .planes
                        .get(plane)
                        .map_or((0, 0), |p| (p.offset, p.stride));
                    (
                        spa_sys::SPA_DATA_DmaBuf,
                        offset,
                        stride,
                        stride.saturating_mul(dmabuf.size.height),
                    )
                }
            };
            data.type_ = data_type;
            data.flags = spa_sys::SPA_DATA_FLAG_READABLE;
            data.fd = i64::from(fd.as_raw_fd());
            data.mapoffset = 0;
            data.maxsize = offset.saturating_add(size);
            data.data = std::ptr::null_mut();
            let chunk = data.chunk;
            if !chunk.is_null() {
                (*chunk).offset = offset;
                (*chunk).size = size;
                (*chunk).stride = stride as i32;
                (*chunk).flags = 0;
            }
        }
    }
}

/// Dequeues the buffers consumers gave back and hands them to the sink as free. PipeWire
/// may run callbacks inside its calls, so `shared` is never borrowed across one.
fn refill(stream: &pw::stream::Stream, shared: &RefCell<Shared>) {
    loop {
        #[allow(unsafe_code)]
        // SAFETY: dequeuing is allowed on the stream's own thread; a null result means none.
        let buffer = unsafe { stream.dequeue_raw_buffer() };
        if buffer.is_null() {
            return;
        }
        #[allow(unsafe_code)]
        // SAFETY: `buffer` is a live buffer of this stream; `user_data` is what
        // `add_buffer` stored (the session buffer + 1), or null for one it didn't fill.
        let index = unsafe { (*buffer).user_data as usize };
        let Some(index) = index.checked_sub(1) else {
            #[allow(unsafe_code)]
            // SAFETY: give back a buffer this stream dequeued and can't use.
            unsafe {
                stream.queue_raw_buffer(buffer)
            };
            continue;
        };
        let mut shared = shared.borrow_mut();
        shared.held.insert(index, buffer);
        if shared.last == Some(index) && shared.kept.is_none() {
            shared.kept = Some(index);
            if shared.resend && shared.streaming {
                drop(shared);
                let _ = stream.trigger_process();
            }
        } else {
            let _ = shared.events.send(Event::Free(index));
        }
    }
}

/// Sends buffer `index`: stamps it and queues it. Called from the process callback.
fn queue(stream: &pw::stream::Stream, shared: &RefCell<Shared>, index: usize) {
    let (buffer, crop) = {
        let mut shared = shared.borrow_mut();
        let Some(buffer) = shared.held.remove(&index) else {
            return;
        };
        (buffer, shared.setup.crop)
    };
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let pts = now.tv_sec as i64 * 1_000_000_000 + now.tv_nsec as i64;
    #[allow(unsafe_code)]
    // SAFETY: `buffer` was dequeued from this stream and not queued since; the metas were
    // asked for with their C sizes, and `spa_buffer_find_meta_data` returns null when one
    // is missing.
    unsafe {
        let spa_buffer = (*buffer).buffer;
        let header = spa_sys::spa_buffer_find_meta_data(
            spa_buffer,
            spa_sys::SPA_META_Header,
            std::mem::size_of::<spa_sys::spa_meta_header>(),
        )
        .cast::<spa_sys::spa_meta_header>();
        if !header.is_null() {
            (*header).pts = pts;
            (*header).flags = 0;
            (*header).dts_offset = 0;
            (*header).seq = (*header).seq.wrapping_add(1);
        }
        let region = spa_sys::spa_buffer_find_meta_data(
            spa_buffer,
            spa_sys::SPA_META_VideoCrop,
            std::mem::size_of::<spa_sys::spa_meta_region>(),
        )
        .cast::<spa_sys::spa_meta_region>();
        if !region.is_null()
            && let Some(crop) = crop
        {
            (*region).region.position.x = crop.position.x;
            (*region).region.position.y = crop.position.y;
            (*region).region.size.width = crop.size.width;
            (*region).region.size.height = crop.size.height;
        }
        stream.queue_raw_buffer(buffer);
    }
    let mut shared = shared.borrow_mut();
    shared.last = Some(index);
    shared.resend = false;
    // An older frame's buffer is free again; this one's is the graph's until it gives it
    // back.
    if let Some(kept) = shared.kept.take()
        && kept != index
    {
        let _ = shared.events.send(Event::Free(kept));
    }
}
