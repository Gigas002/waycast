//! waycast on Wayland: a continuous `ext-image-copy-capture-v1` session into buffers a sink
//! can share, with each frame's damage.

mod buffer;
mod dispatch;
mod error;
mod format;
#[cfg(feature = "kwin")]
mod kwin;
mod session;

pub use error::{Error, Result};
#[cfg(feature = "kwin")]
pub use kwin::{KWinStream, KWinTarget};
pub use session::{Captured, Constraints, Session, Source};
/// The connection, outputs and windows a session starts from.
pub use waycapture_wayland::{CaptureConnection, Error as ConnectError, Output, TopLevel};
