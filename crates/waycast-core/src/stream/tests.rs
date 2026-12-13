use super::*;

fn stream(format: PixelFormat) -> StreamFormat {
    StreamFormat {
        size: Size {
            width: 1280,
            height: 720,
        },
        format,
        fps: NonZeroU32::new(60).unwrap(),
    }
}

#[test]
fn the_line_is_size_ffmpeg_name_and_rate() {
    assert_eq!(
        stream(PixelFormat::Xrgb8888).line().unwrap(),
        "1280x720 bgr0 60"
    );
}

#[test]
fn a_format_ffmpeg_cannot_name_is_an_error_naming_it() {
    let err = stream(PixelFormat::Abgr2101010).line().unwrap_err();
    assert_eq!(err, Error::NoFfmpegName(PixelFormat::Abgr2101010));
    assert!(err.to_string().contains("Abgr2101010"));
}
