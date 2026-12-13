//! What goes wrong publishing a stream.

/// A PipeWire stream that failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Frames came before [`waycast_core::FrameSink::start`], or after the stream stopped.
    #[error("the PipeWire stream isn't running")]
    NotRunning,
    /// The buffers' pixel format has no PipeWire name, or there are no buffers.
    #[error("the buffers can't be published: {0}")]
    Buffers(String),
    /// Duplicating a buffer's fd for PipeWire failed.
    #[error("sharing a buffer with PipeWire failed: {0}")]
    Fd(String),
    /// PipeWire failed: connecting, the stream, or its thread.
    #[error("PipeWire failed: {0}")]
    PipeWire(String),
}
