//! What goes wrong streaming.

/// A stream that failed, with the sink's error type `E`.
#[derive(Debug, thiserror::Error)]
pub enum Error<E> {
    /// The capture session failed.
    #[error(transparent)]
    Session(#[from] waycast_wayland::Error),
    /// Connecting to the compositor failed.
    #[error(transparent)]
    Connect(waycast_wayland::ConnectError),
    /// No output has this name.
    #[error("no output named {0:?}")]
    NoOutput(String),
    /// No window has this identifier.
    #[error("no window with identifier {0:?}")]
    NoToplevel(String),
    /// A region was asked of a window: regions are of outputs.
    #[error("a region can't be taken of a window")]
    RegionOfToplevel,
    /// The compositor has no outputs.
    #[error("the compositor has no outputs")]
    NoOutputs,
    /// The region misses the output.
    #[error("the region misses output {0}")]
    RegionOutside(String),
    /// The compositor offers no buffer waycast can stream.
    #[error("the compositor offers no buffer waycast can stream: {0}")]
    NoBuffers(String),
    /// The frame's format has no name for the format line.
    #[error(transparent)]
    Format(waycast_core::Error),
    /// The sink failed.
    #[error("the sink failed: {0}")]
    Sink(E),
}
