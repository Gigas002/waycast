//! What goes wrong on the GPU.

/// GPU work that failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The Vulkan loader couldn't be loaded.
    #[error("no Vulkan loader: {0}")]
    Loader(String),
    /// No GPU can import dmabufs (or none is behind the render node asked for).
    #[error("no Vulkan GPU with dmabuf import{0}")]
    NoDevice(String),
    /// A Vulkan call failed.
    #[error("{call} failed: {result}")]
    Vulkan {
        /// The call.
        call: &'static str,
        /// Vulkan's result.
        result: String,
    },
    /// No memory type both fits the dmabuf and the GPU offers.
    #[error("no memory type for {0}")]
    Memory(&'static str),
    /// A DRM format the backend doesn't read.
    #[error("the DRM format {0:#010x} isn't read back on Vulkan")]
    Format(u32),
    /// The dmabuf has more than one plane, or no fd.
    #[error("a dmabuf with {planes} planes and {fds} fds can't be imported")]
    Planes {
        /// Planes in the layout.
        planes: usize,
        /// Fds given.
        fds: usize,
    },
    /// The crop reaches past the buffer.
    #[error("the crop is outside the {width}x{height} buffer")]
    Crop {
        /// The buffer's width.
        width: u32,
        /// The buffer's height.
        height: u32,
    },
}

/// The error of the Vulkan call `call`.
pub(crate) fn vulkan(call: &'static str) -> impl Fn(ash::vk::Result) -> Error {
    move |result| Error::Vulkan {
        call,
        result: result.to_string(),
    }
}
