//! waycast's GPU backend on EGL/GL: reads back dmabufs the CPU can't read as they are.

mod attribs;
mod backend;
mod error;
mod gl;

pub use backend::EglBackend;
pub use error::Error;
