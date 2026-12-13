//! What goes wrong in a capture session.

use waycast_core::Size;
use wayland_client::DispatchError;
use wayland_client::backend::WaylandError;

/// A capture session that failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The compositor lacks a global the session needs.
    #[error("the compositor has no {0}")]
    MissingProtocol(&'static str),
    /// Reading or dispatching Wayland events failed.
    #[error("Wayland dispatch failed: {0}")]
    Dispatch(#[from] DispatchError),
    /// The connection to the compositor failed.
    #[error("the Wayland connection failed: {0}")]
    Connection(#[from] WaylandError),
    /// Waiting for the connection failed.
    #[error("waiting for the Wayland connection failed: {0}")]
    Wait(#[from] std::io::Error),
    /// No output has this name (empty: there is no output).
    #[cfg(feature = "kwin")]
    #[error("no output named {0:?}")]
    NoOutput(String),
    /// A region on none of the outputs.
    #[cfg(feature = "kwin")]
    #[error("the region misses every output")]
    RegionMisses,
    /// The compositor stopped the session (the output went away).
    #[error("the compositor stopped the capture session")]
    Stopped,
    /// The compositor accepts none of the shm formats waycast knows, or not this one.
    #[error("the compositor accepts no shm buffer in {0}")]
    NoShmFormat(String),
    /// The compositor accepts no dmabuf in a format waycast knows.
    #[cfg(feature = "dmabuf")]
    #[error("the compositor accepts no dmabuf in a format waycast knows")]
    NoDmabufFormat,
    /// A buffer of this size doesn't fit the protocol's integers.
    #[error("a {}x{} buffer is too big", .0.width, .0.height)]
    BufferTooBig(Size),
    /// Making a memfd for a buffer failed.
    #[error("making shared memory failed: {0}")]
    Memory(std::io::Error),
    /// Allocating GPU memory failed.
    #[cfg(feature = "dmabuf")]
    #[error("allocating a dmabuf failed: {0}")]
    Dmabuf(waycapture_wayland::Error),
    /// The compositor gave up on a frame.
    #[error("the compositor failed the frame ({0})")]
    Failed(String),
    /// The frame size changed: a raw stream can't go on.
    #[error("the frame size changed from {}x{} to {}x{}", .from.width, .from.height, .to.width, .to.height)]
    SizeChanged {
        /// The size the stream started with.
        from: Size,
        /// The new size.
        to: Size,
    },
}

/// A capture session's result.
pub type Result<T> = std::result::Result<T, Error>;
