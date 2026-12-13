//! What goes wrong on the GPU.

/// GPU work that failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// No EGL display could be opened on a GPU.
    #[error("no EGL display on a GPU: {0}")]
    NoDisplay(String),
    /// No EGL device is the GPU behind this DRM node.
    #[error("no EGL device behind {0}")]
    NoDevice(String),
    /// The EGL implementation lacks something the backend needs.
    #[error("EGL lacks {0}")]
    Missing(&'static str),
    /// An EGL call failed.
    #[error("{call} failed: {error}")]
    Egl {
        /// The call.
        call: &'static str,
        /// EGL's error.
        error: String,
    },
    /// A GL call failed.
    #[error("{call} failed with GL error {code:#x}")]
    Gl {
        /// The call.
        call: &'static str,
        /// `glGetError`'s code.
        code: u32,
    },
    /// The dmabuf has more planes than EGL takes, or fewer fds than planes.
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
