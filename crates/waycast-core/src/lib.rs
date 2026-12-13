//! waycast's domain: stream parameters, frame pacing, buffer layouts, format mapping and
//! the ports to a GPU backend and a frame sink, without IO.

#![forbid(unsafe_code)]

pub mod buffer;
mod error;
pub mod format;
pub mod pacing;
pub mod port;
pub mod stream;

pub use buffer::{BufferLayout, DmabufLayout, Plane, ShmLayout, buffer_crop};
pub use error::Error;
pub use pacing::{Pacer, RateLimit};
pub use port::{FrameSink, GpuBackend, Pacing, SinkBuffer};
pub use stream::{StreamFormat, StreamParams};
pub use waycapture_core::{
    CoreError, EmbeddedRegion, LogicalRegion, OutputInfo, PixelFormat, Position, Region, Size,
    bounding_box, parse_slurp_geometry,
};
