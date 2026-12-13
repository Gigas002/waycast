use super::*;
use waycast_core::format::drm_fourcc;

#[test]
fn the_8_bit_rgb_formats_are_read_and_others_are_named() {
    let xr24 = read(drm_fourcc(PixelFormat::Xrgb8888)).unwrap();
    assert_eq!(
        (xr24.format, xr24.bgra, xr24.opaque),
        (vk::Format::B8G8R8A8_UNORM, true, true)
    );
    let ab24 = read(drm_fourcc(PixelFormat::Abgr8888)).unwrap();
    assert_eq!(
        (ab24.format, ab24.bgra, ab24.opaque),
        (vk::Format::R8G8B8A8_UNORM, false, false)
    );
    let xb30 = drm_fourcc(PixelFormat::Xbgr2101010);
    assert_eq!(read(xb30), Err(Error::Format(xb30)));
}

#[test]
fn bgra_is_swapped_and_padding_made_opaque() {
    let mut px = [1, 2, 3, 0, 5, 6, 7, 9];
    to_rgba(&mut px, read(drm_fourcc(PixelFormat::Xrgb8888)).unwrap());
    assert_eq!(px, [3, 2, 1, 0xff, 7, 6, 5, 0xff]);
    let mut px = [1, 2, 3, 4];
    to_rgba(&mut px, read(drm_fourcc(PixelFormat::Abgr8888)).unwrap());
    assert_eq!(px, [1, 2, 3, 4], "already RGBA");
}
