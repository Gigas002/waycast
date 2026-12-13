//! What goes wrong in the domain.

use waycapture_core::PixelFormat;

/// A stream that can't be described or paced as asked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// ffmpeg has no name for the compositor's pixel format.
    #[error("ffmpeg has no pixel format name for {0:?}")]
    NoFfmpegName(PixelFormat),
}
