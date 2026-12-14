//! waycast's frame sink on PipeWire: a video stream whose buffers are the capture
//! session's own, dmabufs passed through untouched.

// TODO: keep track of `pipewire-native` (a pure-Rust PipeWire client, 0.2 on crates.io): once it
// streams video with dmabufs, it could replace `pipewire` and its C library (libpipewire, the
// libspa shim, bindgen and clang to build).

mod error;
mod params;
mod sink;
mod stream;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use error::Error;
pub use sink::PipeWireSink;
