use super::*;

#[test]
fn fourccs_are_drm_s() {
    // drm_fourcc.h: DRM_FORMAT_XRGB8888 is fourcc_code('X', 'R', '2', '4').
    assert_eq!(drm_fourcc(PixelFormat::Xrgb8888), 0x3432_5258);
    assert_eq!(drm_fourcc(PixelFormat::Abgr8888), 0x3432_4241);
}

#[test]
fn every_format_round_trips_its_fourcc() {
    for format in ALL {
        assert_eq!(from_drm_fourcc(drm_fourcc(format)), Some(format));
    }
    assert_eq!(from_drm_fourcc(fourcc_code(b"NV12")), None);
}

#[test]
fn ffmpeg_names_follow_the_byte_order() {
    // XRGB8888 is little-endian: the bytes are B, G, R, X.
    assert_eq!(ffmpeg_name(PixelFormat::Xrgb8888), Some("bgr0"));
    assert_eq!(ffmpeg_name(PixelFormat::Abgr8888), Some("rgba"));
    assert_eq!(ffmpeg_name(PixelFormat::Bgr888), Some("rgb24"));
    assert_eq!(ffmpeg_name(PixelFormat::Abgr2101010), None);
}

#[test]
fn only_bgr888_is_three_bytes() {
    for format in ALL {
        let expected = if format == PixelFormat::Bgr888 { 3 } else { 4 };
        assert_eq!(bytes_per_pixel(format), expected, "{format:?}");
    }
}
