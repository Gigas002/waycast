//! The buffers frames are captured into, as plain descriptions, and the part of one a
//! region keeps.

use waycapture_core::{
    EmbeddedRegion, LogicalRegion, OutputInfo, PixelFormat, Position, Region, Size, Transform,
    physical_crop,
};

use crate::format;

#[cfg(test)]
mod tests;

/// Shared memory: one plane, `stride` bytes a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShmLayout {
    /// The size in pixels, unrotated.
    pub size: Size,
    /// Bytes a row.
    pub stride: u32,
    /// The pixel format.
    pub format: PixelFormat,
}

impl ShmLayout {
    /// The bytes the buffer takes.
    pub fn len(&self) -> usize {
        self.stride as usize * self.size.height as usize
    }

    /// Whether the buffer takes no bytes.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// One plane of a dmabuf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plane {
    /// Where the plane starts in its fd.
    pub offset: u32,
    /// Bytes a row.
    pub stride: u32,
}

/// A GPU buffer: its DRM format and modifier and its planes, one fd each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmabufLayout {
    /// The size in pixels, unrotated.
    pub size: Size,
    /// The DRM fourcc ([`format::drm_fourcc`]).
    pub fourcc: u32,
    /// The DRM format modifier (the tiling); `0` is linear.
    pub modifier: u64,
    /// The planes.
    pub planes: Vec<Plane>,
}

impl DmabufLayout {
    /// The DRM format modifier for a linear buffer, which the CPU reads as it is.
    pub const LINEAR: u64 = 0;
}

/// How a buffer's memory is laid out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BufferLayout {
    /// Shared memory.
    Shm(ShmLayout),
    /// A GPU buffer.
    Dmabuf(DmabufLayout),
}

impl BufferLayout {
    /// The size in pixels, unrotated.
    pub fn size(&self) -> Size {
        match self {
            Self::Shm(shm) => shm.size,
            Self::Dmabuf(dmabuf) => dmabuf.size,
        }
    }

    /// The pixel format, if it is one waycast names.
    pub fn format(&self) -> Option<PixelFormat> {
        match self {
            Self::Shm(shm) => Some(shm.format),
            Self::Dmabuf(dmabuf) => format::from_drm_fourcc(dmabuf.fourcc),
        }
    }
}

/// The part of an unrotated buffer of `size` that `output` shows of `region` (logical
/// pixels in the layout): the stream is never turned, so the region is turned back
/// instead. `None` when the region misses the output.
pub fn buffer_crop(output: &OutputInfo, region: LogicalRegion, size: Size) -> Option<Region> {
    let embedded = EmbeddedRegion::new(region, output.logical_region)?;
    let turned = physical_crop(&embedded, output.transform.rotated_size(size))?;
    Some(unturn(output.transform, turned, size))
}

/// `rect`, in the image a buffer of `size` turned by `transform` makes, back in the
/// buffer's own coordinates.
fn unturn(transform: Transform, rect: Region, size: Size) -> Region {
    let back = match transform {
        Transform::Rotate90 => Transform::Rotate270,
        Transform::Rotate270 => Transform::Rotate90,
        other => other,
    };
    let turned = transform.rotated_size(size);
    let Region {
        position: Position { x, y },
        size: Size { width, height },
    } = rect;
    let (x, y) = (x.max(0) as u32, y.max(0) as u32);
    let a = back.map_pixel(x, y, turned);
    let b = back.map_pixel(
        x + width.saturating_sub(1),
        y + height.saturating_sub(1),
        turned,
    );
    Region {
        position: Position {
            x: a.0.min(b.0) as i32,
            y: a.1.min(b.1) as i32,
        },
        size: Size {
            width: a.0.abs_diff(b.0) + 1,
            height: a.1.abs_diff(b.1) + 1,
        },
    }
}

/// The rows of `crop` (the whole buffer without one) in `data`, a buffer of `layout`,
/// without the stride's padding: what a raw frame is. `None` when `data` is too short.
pub fn rows<'a>(
    data: &'a [u8],
    layout: &ShmLayout,
    crop: Option<Region>,
) -> Option<impl Iterator<Item = &'a [u8]>> {
    let crop = crop.unwrap_or(Region {
        position: Position::default(),
        size: layout.size,
    });
    let bpp = format::bytes_per_pixel(layout.format) as usize;
    let stride = layout.stride as usize;
    let (x, y) = (
        crop.position.x.max(0) as usize,
        crop.position.y.max(0) as usize,
    );
    let (width, height) = (crop.size.width as usize, crop.size.height as usize);
    let row_len = width.checked_mul(bpp)?;
    let first = y.checked_mul(stride)?.checked_add(x.checked_mul(bpp)?)?;
    if height > 0 {
        let end = first
            .checked_add((height - 1).checked_mul(stride)?)?
            .checked_add(row_len)?;
        if end > data.len() || x * bpp + row_len > stride {
            return None;
        }
    }
    Some((0..height).map(move |row| {
        let start = first + row * stride;
        &data[start..start + row_len]
    }))
}
