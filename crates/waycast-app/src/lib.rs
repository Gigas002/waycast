//! waycast's use case: frames from a capture session, through a GPU backend only when one
//! is needed, to a sink.

mod error;
mod gpu;
mod raw;
mod stream;

pub use error::Error;
#[cfg(feature = "dmabuf")]
pub use gpu::compositor_render_node;
#[cfg(feature = "egl")]
pub use gpu::egl_backend;
#[cfg(feature = "vulkan")]
pub use gpu::vulkan_backend;
pub use raw::{NoGpu, RawSink};
pub use stream::{Request, connect, raw_stream_format, stream};
pub use waycast_core::{
    CoreError, DmabufLayout, FrameSink, GpuBackend, LogicalRegion, Pacing, Region, SinkBuffer,
    StreamFormat, StreamParams, parse_slurp_geometry,
};
#[cfg(feature = "egl")]
pub use waycast_egl::EglBackend;
#[cfg(feature = "pipewire")]
pub use waycast_pipewire::{Error as PipeWireError, PipeWireSink};
#[cfg(feature = "vulkan")]
pub use waycast_vulkan::VulkanBackend;
pub use waycast_wayland::{ConnectError, WayshotConnection};
#[cfg(feature = "kwin")]
pub use waycast_wayland::{KWinStream, KWinTarget};
