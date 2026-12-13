//! DRM fourcc to Vulkan format, and a copied image's rows to packed RGBA.

use ash::vk;
use waycast_core::PixelFormat;
use waycast_core::format::from_drm_fourcc;

use crate::Error;

#[cfg(test)]
mod tests;

/// How a DRM format is read: its Vulkan format, whether its bytes are BGRA (swapped to
/// RGBA), and whether its alpha is padding (set opaque).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Read {
    pub format: vk::Format,
    pub bgra: bool,
    pub opaque: bool,
}

/// How `fourcc` is read.
///
/// # Errors
///
/// [`Error::Format`] for a format other than 8-bit RGB with or without alpha.
pub(crate) fn read(fourcc: u32) -> Result<Read, Error> {
    let (format, bgra, opaque) = match from_drm_fourcc(fourcc) {
        Some(PixelFormat::Xrgb8888) => (vk::Format::B8G8R8A8_UNORM, true, true),
        Some(PixelFormat::Argb8888) => (vk::Format::B8G8R8A8_UNORM, true, false),
        Some(PixelFormat::Xbgr8888) => (vk::Format::R8G8B8A8_UNORM, false, true),
        Some(PixelFormat::Abgr8888) => (vk::Format::R8G8B8A8_UNORM, false, false),
        _ => return Err(Error::Format(fourcc)),
    };
    Ok(Read {
        format,
        bgra,
        opaque,
    })
}

/// Turns copied 4-byte pixels in place into RGBA as `read` says.
pub(crate) fn to_rgba(pixels: &mut [u8], read: Read) {
    if !read.bgra && !read.opaque {
        return;
    }
    for px in pixels.as_chunks_mut::<4>().0 {
        if read.bgra {
            px.swap(0, 2);
        }
        if read.opaque {
            px[3] = 0xff;
        }
    }
}
