//! The GPU read-backs on a private headless sway rendering on the GPU: a dmabuf the
//! compositor fills comes back as the screen's pixels (`egl` and `vulkan` features, a GPU).
#![cfg(any(feature = "egl", feature = "vulkan"))]

use std::cell::RefCell;
use std::io::Write;
use std::num::NonZeroU32;
use std::os::fd::BorrowedFd;
use std::rc::Rc;

use waycapture_wayland::sway_gpu_or_skip;
use waycapture_wayland::testing::ONE;
use waycast_app::{
    FrameSink, GpuBackend, Pacing, RawSink, Region, Request, SinkBuffer, StreamParams,
    WayshotConnection, stream,
};

/// What the sink wrote, kept by the test.
#[derive(Clone, Default)]
struct Written(Rc<RefCell<Vec<u8>>>);

impl Write for Written {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A GPU backend, counting its read-backs.
struct Counted<G>(G, Rc<RefCell<usize>>);

impl<G: GpuBackend> GpuBackend for Counted<G> {
    type Error = G::Error;

    fn read_back(
        &mut self,
        layout: &waycast_app::DmabufLayout,
        fds: &[BorrowedFd<'_>],
        crop: Option<Region>,
        out: &mut Vec<u8>,
    ) -> Result<(), Self::Error> {
        *self.1.borrow_mut() += 1;
        self.0.read_back(layout, fds, crop, out)
    }
}

/// A raw sink asking for frames as a stream does (GPU buffers first), stopping after one.
struct OneFrame<G>(RawSink<Written, Counted<G>>);

impl<G: GpuBackend> FrameSink for OneFrame<G>
where
    G::Error: std::fmt::Display,
{
    type Error = std::io::Error;

    fn pacing(&self) -> Pacing {
        Pacing::Capped
    }

    fn start(
        &mut self,
        fps: NonZeroU32,
        crop: Option<Region>,
        buffers: &[SinkBuffer<'_>],
    ) -> std::io::Result<()> {
        self.0.start(fps, crop, buffers)
    }

    fn next_buffer(&mut self) -> std::io::Result<Option<usize>> {
        self.0.next_buffer()
    }

    fn frame(&mut self, index: usize, damage: &[Region]) -> std::io::Result<()> {
        self.0.frame(index, damage)?;
        Err(std::io::Error::other("one frame"))
    }
}

/// Captures one frame into GPU buffers on `sway` and reads it back through `gpu`: the
/// screen's gray, read back once.
fn read_back<G: GpuBackend>(sway: &waycapture_wayland::testing::Sway, gpu: G)
where
    G::Error: std::fmt::Display,
{
    let mut capture = WayshotConnection::from_connection(sway.connect()).unwrap();
    let request = Request {
        output: None,
        toplevel: None,
        params: StreamParams {
            fps: NonZeroU32::new(60).unwrap(),
            cursor: false,
            region: None,
        },
    };
    let written = Written::default();
    let reads = Rc::new(RefCell::new(0));
    let mut sink = OneFrame(RawSink::with_gpu(
        written.clone(),
        Counted(gpu, Rc::clone(&reads)),
    ));
    let ended = stream(&mut capture, &request, &mut sink);
    assert!(
        matches!(&ended, Err(waycast_app::Error::Sink(e)) if e.to_string() == "one frame"),
        "{ended:?}"
    );
    drop(sink);
    assert_eq!(*reads.borrow(), 1, "read back on the GPU");
    let frame = written.0.borrow().clone();
    assert_eq!(frame.len(), 1280 * 720 * 4);
    let middle = (360 * 1280 + 640) * 4;
    assert_eq!(&frame[middle..middle + 4], [0x80, 0x80, 0x80, 0xff]);
}

#[cfg(feature = "egl")]
#[test]
fn a_dmabuf_is_read_back_through_egl() {
    let sway = sway_gpu_or_skip!(ONE);
    // The harness window is 0x808080 gray, tiled over the output.
    let _window = sway.window("waycast.gpu", "gray");
    let node = waycapture_wayland::testing::render_node().expect("the sway's GPU");
    let gpu = match waycast_app::EglBackend::for_render_node(&node) {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    assert_eq!(gpu.render_node(), Some(node.as_path()));
    read_back(&sway, gpu);
}

#[cfg(feature = "vulkan")]
#[test]
fn a_dmabuf_is_read_back_through_vulkan() {
    let sway = sway_gpu_or_skip!(ONE);
    let _window = sway.window("waycast.gpu", "gray");
    let node = waycapture_wayland::testing::render_node().expect("the sway's GPU");
    let gpu = match waycast_app::VulkanBackend::for_render_node(&node) {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    read_back(&sway, gpu);
}

/// The render node `sway` renders on, as the compositor names it to waycast.
fn compositor_node(sway: &waycapture_wayland::testing::Sway) -> std::path::PathBuf {
    let mut capture = WayshotConnection::from_connection(sway.connect()).unwrap();
    let node = waycast_app::compositor_render_node(&mut capture).expect("a GPU sway names it");
    assert_eq!(
        Some(&node),
        waycapture_wayland::testing::render_node().as_ref(),
        "the GPU the harness started sway on"
    );
    node
}

#[cfg(feature = "egl")]
#[test]
fn egl_reads_back_on_the_compositor_s_gpu() {
    let sway = sway_gpu_or_skip!(ONE);
    let node = compositor_node(&sway);
    // It took the first GPU, which on a machine with two may be another.
    let gpu = waycast_app::egl_backend(Some(&node)).expect("an EGL display");
    assert_eq!(gpu.render_node(), Some(node.as_path()));
}

#[cfg(feature = "vulkan")]
#[test]
fn vulkan_reads_back_on_the_compositor_s_gpu() {
    let sway = sway_gpu_or_skip!(ONE);
    let node = compositor_node(&sway);
    // It took the first GPU, which on a machine with two may be another.
    let gpu = match waycast_app::vulkan_backend(Some(&node)) {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    assert_eq!(gpu.render_node(), Some(node.as_path()));
}
