//! Live tests against a private PipeWire daemon in a temporary directory, with a consumer
//! that links itself to a stream and records what it receives. Never touches the user's
//! PipeWire.

use std::cell::RefCell;
use std::num::NonZeroU32;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pipewire::{
    self as pw,
    properties::properties,
    spa::{
        pod::{Pod, Value},
        sys as spa_sys,
        utils::{Direction, Fraction},
    },
    stream::{StreamFlags, StreamRc, StreamState},
};
use waycast_core::{BufferLayout, PixelFormat};

use crate::params;

/// Whether live tests must run rather than skip: `WAYCAPTURE_LIVE_TESTS=1`, as in CI.
pub fn live_tests_required() -> bool {
    std::env::var_os("WAYCAPTURE_LIVE_TESTS").is_some_and(|v| v == "1")
}

/// Polls `f` until it returns `Some`, for up to 10 seconds.
///
/// # Panics
///
/// When `f` returns `None` for 10 seconds.
pub fn wait_for<T>(mut f: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(value) = f() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A private PipeWire daemon, killed on drop.
#[derive(Debug)]
pub struct PipeWire {
    child: Child,
    dir: tempfile::TempDir,
}

/// Starts a [`PipeWire`], or returns early from the test when `pipewire` is unavailable.
#[macro_export]
macro_rules! pipewire_or_skip {
    () => {
        match $crate::testing::PipeWire::start() {
            Some(pipewire) => pipewire,
            None => return,
        }
    };
}

impl PipeWire {
    /// Starts `pipewire` with its runtime directory in a new temporary directory and waits
    /// for its socket. `None` when `pipewire` isn't installed, unless live tests are
    /// required.
    ///
    /// # Panics
    ///
    /// When the daemon doesn't come up, or isn't installed while live tests are required.
    pub fn start() -> Option<Self> {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let child = match Command::new("pipewire")
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", dir.path())
            .env("XDG_RUNTIME_DIR", dir.path())
            .env("PIPEWIRE_RUNTIME_DIR", dir.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(e) if !live_tests_required() => {
                eprintln!("skipped: pipewire unavailable ({e})");
                return None;
            }
            Err(e) => panic!("pipewire is required for live tests: {e}"),
        };
        let pipewire = Self { child, dir };
        wait_for(|| pipewire.socket().exists().then_some(()));
        Some(pipewire)
    }

    /// The daemon's socket, for [`crate::PipeWireSink::with_remote`].
    pub fn socket(&self) -> PathBuf {
        self.dir.path().join("pipewire-0")
    }

    /// Its runtime directory (`PIPEWIRE_RUNTIME_DIR` for programs run against it).
    pub fn runtime_dir(&self) -> &Path {
        self.dir.path()
    }
}

impl Drop for PipeWire {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What a consumer got in one buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    /// `SPA_DATA_MemFd` or `SPA_DATA_DmaBuf`.
    pub data_type: u32,
    /// The chunk's size and stride.
    pub size: u32,
    /// Bytes a row.
    pub stride: i32,
    /// The pixels, read from a memfd; `None` for a dmabuf.
    pub bytes: Option<Vec<u8>>,
    /// The crop meta's `(x, y, width, height)`, if set.
    pub crop: Option<(i32, i32, u32, u32)>,
}

/// A stream linked to a producer's node, recording each buffer it gets.
pub struct Consumer {
    frames: mpsc::Receiver<Received>,
    control: pw::channel::Sender<Control>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Consumer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Consumer").finish_non_exhaustive()
    }
}

impl Consumer {
    /// Connects to `pipewire`, accepting only `layout`'s size and kind of memory in
    /// `format`, at exactly `fps` as the highest rate, and links itself to node `producer`.
    pub fn connect(
        pipewire: &PipeWire,
        producer: u32,
        layout: &BufferLayout,
        format: PixelFormat,
        fps: NonZeroU32,
    ) -> Self {
        let max_rate = Value::Fraction(Fraction {
            num: fps.get(),
            denom: 1,
        });
        let pod = params::format_at(layout, format, max_rate);
        let socket = pipewire.socket();
        let (frames_tx, frames) = mpsc::channel();
        let (control, control_rx) = pw::channel::channel::<Control>();
        let thread = std::thread::spawn(move || {
            consume(&socket, producer, &pod, &frames_tx, control_rx).expect("the consumer");
        });
        Self {
            frames,
            control,
            thread: Some(thread),
        }
    }

    /// Pauses (`false`) or resumes the consumer's stream: a paused consumer takes no
    /// buffers, and the producer pauses with it.
    pub fn set_active(&self, active: bool) {
        let _ = self.control.send(Control::Active(active));
    }

    /// The next buffer received, within 10 seconds.
    pub fn next(&self) -> Option<Received> {
        self.frames.recv_timeout(Duration::from_secs(10)).ok()
    }
}

impl Drop for Consumer {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What the test tells the consumer's thread.
enum Control {
    Active(bool),
    Stop,
}

fn consume(
    socket: &Path,
    producer: u32,
    pod: &[u8],
    frames: &mpsc::Sender<Received>,
    control: pw::channel::Receiver<Control>,
) -> Result<(), pw::Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = context.connect_rc(Some(properties! {
        *pw::keys::REMOTE_NAME => socket.to_string_lossy().into_owned(),
    }))?;
    let stream = StreamRc::new(
        core.clone(),
        "waycast-test-consumer",
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
        },
    )?;
    // Links the producer's output port to this stream's input port once both exist, as
    // `pw-link` does: there is no session manager to link them.
    let ports = Rc::new(RefCell::new(Ports::default()));
    let registry = core.get_registry_rc()?;
    let _registry_listener = registry
        .add_listener_local()
        .global({
            let ports = Rc::clone(&ports);
            let core = core.clone();
            move |global| {
                if global.type_ != pw::types::ObjectType::Port {
                    return;
                }
                let Some(props) = global.props else {
                    return;
                };
                let node = props.get("node.id").and_then(|id| id.parse::<u32>().ok());
                let mut ports = ports.borrow_mut();
                match (props.get("port.direction"), node) {
                    (Some("out"), Some(node)) if node == producer => ports.output = Some(global.id),
                    (Some("in"), Some(node)) => {
                        ports.inputs.push((node, global.id));
                    }
                    _ => return,
                }
                ports.link(&core, producer);
            }
        })
        .register();
    let frames = frames.clone();
    let _listener = stream
        .add_local_listener::<()>()
        .state_changed({
            let ports = Rc::clone(&ports);
            let core = core.clone();
            move |stream, _, _, new| {
                if matches!(new, StreamState::Paused) {
                    let mut ports = ports.borrow_mut();
                    ports.consumer = Some(stream.node_id());
                    ports.link(&core, producer);
                }
            }
        })
        .param_changed(|stream, _, id, param| {
            // Read crop meta, as consumers such as OBS do.
            if id != pw::spa::param::ParamType::Format.as_raw() || param.is_none() {
                return;
            }
            let crop = params::meta(
                spa_sys::SPA_META_VideoCrop,
                std::mem::size_of::<spa_sys::spa_meta_region>(),
            );
            let mut pods: Vec<&Pod> = Pod::from_bytes(&crop).into_iter().collect();
            let _ = stream.update_params(&mut pods);
        })
        .process(move |stream, _| {
            while let Some(mut buffer) = stream.dequeue_buffer() {
                let crop = buffer
                    .find_meta::<pw::spa::buffer::meta::MetaVideoCrop>()
                    .map(|meta| {
                        let (p, s) = (meta.meta_region().position(), meta.meta_region().size());
                        (p.x, p.y, s.width, s.height)
                    })
                    .filter(|&(_, _, width, height)| width > 0 && height > 0);
                let Some(data) = buffer.datas_mut().first_mut() else {
                    continue;
                };
                let chunk = data.chunk();
                let (size, stride, offset) = (chunk.size(), chunk.stride(), chunk.offset());
                let data_type = data.type_().as_raw();
                let bytes = (data_type == spa_sys::SPA_DATA_MemFd).then(|| {
                    #[allow(unsafe_code)]
                    // SAFETY: the fd is the buffer's memfd, open while the buffer is held.
                    let fd = unsafe { BorrowedFd::borrow_raw(data.fd()) };
                    read(fd.as_fd(), offset, size)
                });
                let _ = frames.send(Received {
                    data_type,
                    size,
                    stride,
                    bytes,
                    crop,
                });
            }
        })
        .register()?;
    let Some(format) = Pod::from_bytes(pod) else {
        return Err(pw::Error::CreationFailed);
    };
    stream.connect(Direction::Input, None, StreamFlags::empty(), &mut [format])?;
    let _control = control.attach(mainloop.loop_(), {
        let mainloop = mainloop.clone();
        let stream = stream.clone();
        move |control| match control {
            Control::Active(active) => {
                let _ = stream.set_active(active);
            }
            Control::Stop => mainloop.quit(),
        }
    });
    mainloop.run();
    let _ = stream.disconnect();
    Ok(())
}

/// The ports to link, as the registry announces them.
#[derive(Default)]
struct Ports {
    output: Option<u32>,
    /// `(node, port)` of every input port seen.
    inputs: Vec<(u32, u32)>,
    consumer: Option<u32>,
    link: Option<pw::link::Link>,
}

impl Ports {
    /// Links the producer's output to the consumer's input, once both are known.
    fn link(&mut self, core: &pw::core::CoreRc, producer: u32) {
        let (Some(output), Some(consumer), None) = (self.output, self.consumer, &self.link) else {
            return;
        };
        let Some(&(_, input)) = self.inputs.iter().find(|(node, _)| *node == consumer) else {
            return;
        };
        self.link = core
            .create_object::<pw::link::Link>(
                "link-factory",
                &properties! {
                    "link.output.node" => producer.to_string(),
                    "link.output.port" => output.to_string(),
                    "link.input.node" => consumer.to_string(),
                    "link.input.port" => input.to_string(),
                    "object.linger" => "false",
                },
            )
            .ok();
    }
}

fn read(fd: BorrowedFd<'_>, offset: u32, size: u32) -> Vec<u8> {
    let mut bytes = vec![0; size as usize];
    let n = rustix::io::pread(fd, &mut bytes, u64::from(offset)).unwrap_or(0);
    bytes.truncate(n);
    bytes
}
