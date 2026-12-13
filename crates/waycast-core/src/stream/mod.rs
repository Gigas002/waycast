//! What a stream is asked for and what it turns out to be.

use std::num::NonZeroU32;

use waycapture_core::{LogicalRegion, PixelFormat, Size};

use crate::{Error, format};

#[cfg(test)]
mod tests;

/// What the stream is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamParams {
    /// Frames a second.
    pub fps: NonZeroU32,
    /// Whether the cursor is painted into the frames.
    pub cursor: bool,
    /// The part of the layout to stream, in logical pixels; the whole output without one.
    pub region: Option<LogicalRegion>,
}

/// The frames a stream gives: their size, pixel format and rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamFormat {
    /// The size of a frame in pixels.
    pub size: Size,
    /// The compositor's pixel format, passed on as it is.
    pub format: PixelFormat,
    /// Frames a second.
    pub fps: NonZeroU32,
}

impl StreamFormat {
    /// The line `waycast --print-format` prints: `WIDTHxHEIGHT PIX_FMT FPS`, with ffmpeg's
    /// pixel format name (`1280x720 bgr0 60`).
    ///
    /// # Errors
    ///
    /// [`Error::NoFfmpegName`] when ffmpeg has no name for the format.
    pub fn line(&self) -> Result<String, Error> {
        let name = format::ffmpeg_name(self.format).ok_or(Error::NoFfmpegName(self.format))?;
        Ok(format!(
            "{}x{} {name} {}",
            self.size.width, self.size.height, self.fps
        ))
    }
}
