//! The attribute list `eglCreateImage` takes to import a dmabuf
//! (`EGL_EXT_image_dma_buf_import` with `_modifiers`).

use std::os::fd::{AsRawFd, BorrowedFd};

use r_egl as egl;
use waycast_core::DmabufLayout;

use crate::Error;

#[cfg(test)]
mod tests;

/// `(fd, offset, pitch, modifier lo, modifier hi)` attributes of each of the four planes.
const PLANES: [[egl::Int; 5]; 4] = [
    [
        egl::DMA_BUF_PLANE0_FD_EXT,
        egl::DMA_BUF_PLANE0_OFFSET_EXT,
        egl::DMA_BUF_PLANE0_PITCH_EXT,
        egl::DMA_BUF_PLANE0_MODIFIER_LO_EXT,
        egl::DMA_BUF_PLANE0_MODIFIER_HI_EXT,
    ],
    [
        egl::DMA_BUF_PLANE1_FD_EXT,
        egl::DMA_BUF_PLANE1_OFFSET_EXT,
        egl::DMA_BUF_PLANE1_PITCH_EXT,
        egl::DMA_BUF_PLANE1_MODIFIER_LO_EXT,
        egl::DMA_BUF_PLANE1_MODIFIER_HI_EXT,
    ],
    [
        egl::DMA_BUF_PLANE2_FD_EXT,
        egl::DMA_BUF_PLANE2_OFFSET_EXT,
        egl::DMA_BUF_PLANE2_PITCH_EXT,
        egl::DMA_BUF_PLANE2_MODIFIER_LO_EXT,
        egl::DMA_BUF_PLANE2_MODIFIER_HI_EXT,
    ],
    [
        egl::DMA_BUF_PLANE3_FD_EXT,
        egl::DMA_BUF_PLANE3_OFFSET_EXT,
        egl::DMA_BUF_PLANE3_PITCH_EXT,
        egl::DMA_BUF_PLANE3_MODIFIER_LO_EXT,
        egl::DMA_BUF_PLANE3_MODIFIER_HI_EXT,
    ],
];

/// The attributes importing `layout` over `fds` (one a plane), ending in `ATTRIB_NONE`.
/// EGL doesn't take the fds: they must stay open until `eglCreateImage` returns.
pub(crate) fn dmabuf(
    layout: &DmabufLayout,
    fds: &[BorrowedFd<'_>],
) -> Result<Vec<egl::Attrib>, Error> {
    if layout.planes.is_empty()
        || layout.planes.len() > PLANES.len()
        || fds.len() < layout.planes.len()
    {
        return Err(Error::Planes {
            planes: layout.planes.len(),
            fds: fds.len(),
        });
    }
    let mut attribs = vec![
        egl::WIDTH as egl::Attrib,
        layout.size.width as egl::Attrib,
        egl::HEIGHT as egl::Attrib,
        layout.size.height as egl::Attrib,
        egl::LINUX_DRM_FOURCC_EXT as egl::Attrib,
        layout.fourcc as egl::Attrib,
    ];
    for ((plane, fd), keys) in layout.planes.iter().zip(fds).zip(PLANES) {
        let [fd_key, offset_key, pitch_key, lo_key, hi_key] = keys.map(|k| k as egl::Attrib);
        attribs.extend([
            fd_key,
            fd.as_raw_fd() as egl::Attrib,
            offset_key,
            plane.offset as egl::Attrib,
            pitch_key,
            plane.stride as egl::Attrib,
            lo_key,
            (layout.modifier & 0xffff_ffff) as egl::Attrib,
            hi_key,
            (layout.modifier >> 32) as egl::Attrib,
        ]);
    }
    attribs.push(egl::ATTRIB_NONE);
    Ok(attribs)
}
