//! A frame's pixel format as DRM (a fourcc, as dmabufs and PipeWire name it) and ffmpeg
//! (`-pix_fmt`) name it. The bytes are the same: these are names, never conversions.

use waycapture_core::PixelFormat;

#[cfg(test)]
mod tests;

/// Every format, in the order the compositor's shm formats are preferred.
pub const ALL: [PixelFormat; 7] = [
    PixelFormat::Xrgb8888,
    PixelFormat::Argb8888,
    PixelFormat::Xbgr8888,
    PixelFormat::Abgr8888,
    PixelFormat::Bgr888,
    PixelFormat::Xbgr2101010,
    PixelFormat::Abgr2101010,
];

const fn fourcc_code(code: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*code)
}

/// The DRM fourcc of `format` (`drm_fourcc.h`).
pub fn drm_fourcc(format: PixelFormat) -> u32 {
    fourcc_code(match format {
        PixelFormat::Xrgb8888 => b"XR24",
        PixelFormat::Argb8888 => b"AR24",
        PixelFormat::Xbgr8888 => b"XB24",
        PixelFormat::Abgr8888 => b"AB24",
        PixelFormat::Bgr888 => b"BG24",
        PixelFormat::Xbgr2101010 => b"XB30",
        PixelFormat::Abgr2101010 => b"AB30",
    })
}

/// The format a DRM fourcc names, if it is one of [`ALL`].
pub fn from_drm_fourcc(fourcc: u32) -> Option<PixelFormat> {
    ALL.into_iter().find(|&f| drm_fourcc(f) == fourcc)
}

/// ffmpeg's name for `format` (`-pix_fmt`), or `None` where ffmpeg has none
/// (`ABGR2101010`).
pub fn ffmpeg_name(format: PixelFormat) -> Option<&'static str> {
    Some(match format {
        PixelFormat::Xrgb8888 => "bgr0",
        PixelFormat::Argb8888 => "bgra",
        PixelFormat::Xbgr8888 => "rgb0",
        PixelFormat::Abgr8888 => "rgba",
        PixelFormat::Bgr888 => "rgb24",
        PixelFormat::Xbgr2101010 => "x2bgr10le",
        PixelFormat::Abgr2101010 => return None,
    })
}

/// Bytes a pixel of `format` takes.
pub fn bytes_per_pixel(format: PixelFormat) -> u32 {
    match format {
        PixelFormat::Bgr888 => 3,
        _ => 4,
    }
}
