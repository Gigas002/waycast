//! waycast's frame sink on PipeWire: a video stream whose buffers are the capture
//! session's own, dmabufs passed through untouched.

mod error;
mod params;
mod sink;
mod stream;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use error::Error;
pub use sink::PipeWireSink;
