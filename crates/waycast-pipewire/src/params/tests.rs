use super::*;
use waycast_core::{DmabufLayout, Plane, ShmLayout, Size};

fn value(object: &Object, key: u32) -> &Value {
    &object
        .properties
        .iter()
        .find(|p| p.key == key)
        .unwrap_or_else(|| panic!("no property {key}"))
        .value
}

fn shm() -> BufferLayout {
    BufferLayout::Shm(ShmLayout {
        size: Size::from((1280, 720)),
        stride: 5120,
        format: PixelFormat::Xrgb8888,
    })
}

fn dmabuf() -> BufferLayout {
    BufferLayout::Dmabuf(DmabufLayout {
        size: Size::from((1280, 720)),
        fourcc: u32::from_le_bytes(*b"XR24"),
        modifier: 0x0300_0000_0060_6014,
        planes: vec![Plane {
            offset: 0,
            stride: 5120,
        }],
    })
}

fn fps() -> NonZeroU32 {
    NonZeroU32::new(60).unwrap()
}

#[test]
fn video_formats_name_the_same_bytes() {
    // XRGB8888 is little-endian: B, G, R, X in memory, PipeWire's BGRx.
    assert_eq!(video_format(PixelFormat::Xrgb8888), VideoFormat::BGRx);
    assert_eq!(video_format(PixelFormat::Abgr8888), VideoFormat::RGBA);
}

#[test]
fn the_format_is_the_buffers_own_at_a_variable_rate() {
    let format = read(&format(&shm(), PixelFormat::Xrgb8888, fps()));
    assert_eq!(format.id, ParamType::EnumFormat.as_raw());
    assert_eq!(
        value(&format, FormatProperties::VideoFormat.as_raw()),
        &Value::Id(Id(VideoFormat::BGRx.as_raw()))
    );
    assert_eq!(
        value(&format, FormatProperties::VideoSize.as_raw()),
        &Value::Rectangle(Rectangle {
            width: 1280,
            height: 720
        })
    );
    assert_eq!(
        value(&format, FormatProperties::VideoMaxFramerate.as_raw()),
        &Value::Choice(ChoiceValue::Fraction(Choice(
            ChoiceFlags::empty(),
            ChoiceEnum::Range {
                default: Fraction { num: 60, denom: 1 },
                min: Fraction { num: 0, denom: 1 },
                max: Fraction {
                    num: i32::MAX as u32,
                    denom: 1
                },
            }
        ))),
        "any rate the consumer asks for"
    );
    assert!(
        !format
            .properties
            .iter()
            .any(|p| p.key == FormatProperties::VideoModifier.as_raw()),
        "shm has no modifier"
    );
}

#[test]
fn a_dmabuf_format_carries_its_modifier_as_mandatory() {
    let format = read(&format(&dmabuf(), PixelFormat::Xrgb8888, fps()));
    let modifier = format
        .properties
        .iter()
        .find(|p| p.key == FormatProperties::VideoModifier.as_raw())
        .expect("a modifier");
    assert_eq!(modifier.value, Value::Long(0x0300_0000_0060_6014));
    assert!(modifier.flags.contains(PropertyFlags::MANDATORY));
}

#[test]
fn buffers_are_the_session_s_count_in_its_kind_of_memory() {
    let shm = read(&buffers(&shm(), 2));
    assert_eq!(value(&shm, sys::SPA_PARAM_BUFFERS_buffers), &Value::Int(2));
    assert_eq!(
        value(&shm, sys::SPA_PARAM_BUFFERS_dataType),
        &Value::Int(1 << sys::SPA_DATA_MemFd)
    );
    assert_eq!(
        value(&shm, sys::SPA_PARAM_BUFFERS_size),
        &Value::Int(5120 * 720)
    );
    let dmabuf = read(&buffers(&dmabuf(), 3));
    assert_eq!(
        value(&dmabuf, sys::SPA_PARAM_BUFFERS_blocks),
        &Value::Int(1)
    );
    assert_eq!(
        value(&dmabuf, sys::SPA_PARAM_BUFFERS_dataType),
        &Value::Int(1 << sys::SPA_DATA_DmaBuf)
    );
}

#[test]
fn a_meta_names_its_kind_and_size() {
    let meta = read(&meta(sys::SPA_META_Header, 32));
    assert_eq!(
        value(&meta, sys::SPA_PARAM_META_type),
        &Value::Id(Id(sys::SPA_META_Header))
    );
    assert_eq!(value(&meta, sys::SPA_PARAM_META_size), &Value::Int(32));
}

#[test]
fn only_a_dmabuf_format_is_a_dmabuf_s() {
    for (layout, dmabuf) in [(dmabuf(), true), (shm(), false)] {
        let bytes = format(&layout, PixelFormat::Xrgb8888, fps());
        assert_eq!(is_dmabuf(Pod::from_bytes(&bytes).expect("a pod")), dmabuf);
    }
}

#[test]
fn the_settled_max_rate_is_read_in_whole_frames() {
    for (num, denom, fps) in [
        (60, 1, Some(60)),
        (24000, 1001, Some(23)),
        (1, 2, Some(1)),
        (0, 1, None),
        (60, 0, None),
    ] {
        let rate = Value::Fraction(Fraction { num, denom });
        let bytes = format_at(&shm(), PixelFormat::Xrgb8888, rate);
        let max = max_fps(Pod::from_bytes(&bytes).expect("a pod"));
        assert_eq!(max.map(NonZeroU32::get), fps, "{num}/{denom}");
    }
}
