//! What can go wrong, and the exit code for it.

use std::io;

/// waycast failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum RunError {
    /// A bad argument (exit code 2).
    #[error("{0}")]
    Usage(String),
    /// Connecting to the compositor failed (exit code 1).
    #[error(transparent)]
    Connect(#[from] waycast_app::ConnectError),
    /// Raw frames (or `--print-format`) where KWin may be the compositor: it lacks
    /// ext-image-copy-capture and streams only to PipeWire (exit code 1).
    #[cfg(feature = "kwin")]
    #[error("{0} (on KDE, KWin streams only with --pipewire)")]
    NoRawCapture(waycast_app::ConnectError),
    /// The stream failed (exit code 1).
    #[error(transparent)]
    Stream(Box<dyn std::error::Error + Send + Sync>),
    /// Writing stdout failed (exit code 1).
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl RunError {
    /// 2 for bad usage, 1 for everything else.
    pub(crate) fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) => 2,
            Self::Connect(_) | Self::Stream(_) | Self::Io(_) => 1,
            #[cfg(feature = "kwin")]
            Self::NoRawCapture(_) => 1,
        }
    }
}
