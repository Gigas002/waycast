//! The command line.

use std::num::NonZeroU32;

use clap::Parser;

#[cfg(test)]
mod tests;

/// Stream a Wayland output or window: raw frames on stdout, or a PipeWire stream.
///
/// Raw frames are the compositor's pixels as they are, rows packed, nothing else on
/// stdout, at exactly --fps (the last frame repeats while the screen doesn't change).
/// --print-format says what they are, for example:
///
///   read size fmt fps < <(waycast --print-format)
///   waycast | ffmpeg -f rawvideo -video_size $size -pix_fmt $fmt -framerate $fps -i - out.mkv
#[derive(Debug, Parser)]
#[command(version, about, long_about, verbatim_doc_comment)]
pub(crate) struct Cli {
    /// The output to stream (`DP-1`); the first one by default.
    #[arg(short, long, value_name = "NAME")]
    pub(crate) output: Option<String>,

    /// Stream a window instead, by the identifier the compositor gives it
    /// (`wayshot --list-toplevels` lists them). A resize ends the stream.
    #[arg(long, value_name = "IDENTIFIER", conflicts_with_all = ["output", "geometry"])]
    pub(crate) toplevel: Option<String>,

    /// Frames a second: exactly this many raw frames, at most this many on PipeWire.
    #[arg(long, value_name = "N", default_value = "30")]
    pub(crate) fps: NonZeroU32,

    /// Paint the cursor into the frames.
    #[arg(short, long)]
    pub(crate) cursor: bool,

    /// Stream only this region of the output, a slurp geometry `X,Y WxH` in logical
    /// coordinates of the layout (`waysip` prints one). Raw frames are its rows; PipeWire
    /// frames are whole, with a crop.
    #[arg(short = 'G', long, value_name = "GEOMETRY", verbatim_doc_comment)]
    pub(crate) geometry: Option<String>,

    /// Print what raw frames are, `WIDTHxHEIGHT PIX_FMT FPS` (ffmpeg's pixel format name),
    /// and exit.
    #[arg(long)]
    #[cfg_attr(feature = "pipewire", arg(conflicts_with = "pipewire"))]
    pub(crate) print_format: bool,

    /// Publish a PipeWire stream instead: print its node id, then stream until stopped.
    #[cfg(feature = "pipewire")]
    #[arg(long)]
    pub(crate) pipewire: bool,
}
