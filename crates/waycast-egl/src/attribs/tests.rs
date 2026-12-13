use std::os::fd::{AsFd, BorrowedFd};

use waycast_core::{Plane, Size};

use super::*;

fn layout(planes: usize) -> DmabufLayout {
    DmabufLayout {
        size: Size::from((64, 32)),
        fourcc: u32::from_le_bytes(*b"XR24"),
        modifier: 0x0300_0000_0060_6014,
        planes: (0..planes as u32)
            .map(|i| Plane {
                offset: i * 4096,
                stride: 256,
            })
            .collect(),
    }
}

fn value(attribs: &[egl::Attrib], key: egl::Int) -> egl::Attrib {
    let at = attribs
        .chunks(2)
        .position(|pair| pair[0] == key as egl::Attrib)
        .unwrap_or_else(|| panic!("no {key:#x}"));
    attribs[at * 2 + 1]
}

#[test]
fn one_plane_with_its_split_modifier_and_a_terminator() {
    let stdin = std::io::stdin();
    let fd: BorrowedFd<'_> = stdin.as_fd();
    let attribs = dmabuf(&layout(1), &[fd]).unwrap();
    assert_eq!(value(&attribs, egl::WIDTH), 64);
    assert_eq!(value(&attribs, egl::HEIGHT), 32);
    assert_eq!(
        value(&attribs, egl::LINUX_DRM_FOURCC_EXT),
        u32::from_le_bytes(*b"XR24") as egl::Attrib
    );
    assert_eq!(value(&attribs, egl::DMA_BUF_PLANE0_PITCH_EXT), 256);
    assert_eq!(
        value(&attribs, egl::DMA_BUF_PLANE0_MODIFIER_LO_EXT),
        0x0060_6014
    );
    assert_eq!(
        value(&attribs, egl::DMA_BUF_PLANE0_MODIFIER_HI_EXT),
        0x0300_0000
    );
    assert_eq!(attribs.last(), Some(&egl::ATTRIB_NONE));
    assert_eq!(attribs.len() % 2, 1, "pairs, then the terminator");
}

#[test]
fn every_plane_gets_its_own_keys() {
    let stdin = std::io::stdin();
    let fd = stdin.as_fd();
    let attribs = dmabuf(&layout(2), &[fd, fd]).unwrap();
    assert_eq!(value(&attribs, egl::DMA_BUF_PLANE1_OFFSET_EXT), 4096);
}

#[test]
fn too_few_fds_or_too_many_planes_are_errors() {
    let stdin = std::io::stdin();
    let fd = stdin.as_fd();
    assert_eq!(
        dmabuf(&layout(2), &[fd]),
        Err(Error::Planes { planes: 2, fds: 1 })
    );
    assert_eq!(
        dmabuf(&layout(5), &[fd; 5]),
        Err(Error::Planes { planes: 5, fds: 5 })
    );
    assert_eq!(
        dmabuf(&layout(0), &[]),
        Err(Error::Planes { planes: 0, fds: 0 })
    );
}
