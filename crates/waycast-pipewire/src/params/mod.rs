//! The stream's parameters as SPA pods: the format it offers, its buffers and their meta.

use std::io::Cursor;
use std::num::NonZeroU32;

use pipewire::spa::{
    param::{
        ParamType,
        format::{FormatProperties, MediaSubtype, MediaType},
        video::{VideoFormat, VideoInfoRaw},
    },
    pod::{ChoiceValue, Object, Pod, Property, PropertyFlags, Value, serialize::PodSerializer},
    sys,
    utils::{Choice, ChoiceEnum, ChoiceFlags, Fraction, Id, Rectangle, SpaTypes},
};
use waycast_core::{BufferLayout, PixelFormat};

#[cfg(test)]
mod tests;

/// PipeWire's name for `format`: the same bytes in memory order.
pub(crate) fn video_format(format: PixelFormat) -> VideoFormat {
    match format {
        PixelFormat::Xrgb8888 => VideoFormat::BGRx,
        PixelFormat::Argb8888 => VideoFormat::BGRA,
        PixelFormat::Xbgr8888 => VideoFormat::RGBx,
        PixelFormat::Abgr8888 => VideoFormat::RGBA,
        PixelFormat::Bgr888 => VideoFormat::RGB,
        PixelFormat::Xbgr2101010 => VideoFormat::xBGR_210LE,
        PixelFormat::Abgr2101010 => VideoFormat::ABGR_210LE,
    }
}

fn property(key: u32, value: Value) -> Property {
    Property {
        key,
        flags: PropertyFlags::empty(),
        value,
    }
}

fn serialize(object: Object) -> Vec<u8> {
    PodSerializer::serialize(Cursor::new(Vec::new()), &Value::Object(object))
        .map(|(cursor, _)| cursor.into_inner())
        .unwrap_or_default()
}

/// A format the stream offers: `layout`'s own, at a variable rate up to the one the consumer
/// asks for (`fps` when it has no wish), with a dmabuf's modifier (a consumer that can't
/// import it takes only a format without one).
pub(crate) fn format(layout: &BufferLayout, format: PixelFormat, fps: NonZeroU32) -> Vec<u8> {
    let fraction = |num| Fraction { num, denom: 1 };
    let max_rate = Value::Choice(ChoiceValue::Fraction(Choice(
        ChoiceFlags::empty(),
        ChoiceEnum::Range {
            default: fraction(fps.get()),
            min: fraction(0),
            max: fraction(i32::MAX as u32),
        },
    )));
    format_at(layout, format, max_rate)
}

/// [`format`] with `max_rate` as its highest frame rate.
pub(crate) fn format_at(layout: &BufferLayout, format: PixelFormat, max_rate: Value) -> Vec<u8> {
    let size = layout.size();
    let mut properties = vec![
        property(
            FormatProperties::MediaType.as_raw(),
            Value::Id(Id(MediaType::Video.as_raw())),
        ),
        property(
            FormatProperties::MediaSubtype.as_raw(),
            Value::Id(Id(MediaSubtype::Raw.as_raw())),
        ),
        property(
            FormatProperties::VideoFormat.as_raw(),
            Value::Id(Id(video_format(format).as_raw())),
        ),
        property(
            FormatProperties::VideoSize.as_raw(),
            Value::Rectangle(Rectangle {
                width: size.width,
                height: size.height,
            }),
        ),
        property(
            FormatProperties::VideoFramerate.as_raw(),
            Value::Fraction(Fraction { num: 0, denom: 1 }),
        ),
        property(FormatProperties::VideoMaxFramerate.as_raw(), max_rate),
    ];
    if let BufferLayout::Dmabuf(dmabuf) = layout {
        properties.push(Property {
            key: FormatProperties::VideoModifier.as_raw(),
            flags: PropertyFlags::MANDATORY,
            value: Value::Long(dmabuf.modifier as i64),
        });
    }
    serialize(Object {
        type_: SpaTypes::ObjectParamFormat.as_raw(),
        id: ParamType::EnumFormat.as_raw(),
        properties,
    })
}

/// Whether the format a consumer settled on is a dmabuf's: it has a modifier.
pub(crate) fn is_dmabuf(format: &Pod) -> bool {
    format.as_object().is_ok_and(|object| {
        object
            .find_prop(Id(FormatProperties::VideoModifier.as_raw()))
            .is_some()
    })
}

/// The highest frame rate of the format a consumer settled on, in whole frames a second (at
/// least 1); `None` when it names none, or 0 (no limit).
pub(crate) fn max_fps(format: &Pod) -> Option<NonZeroU32> {
    // PipeWire leaves a settled value in a choice of one, which this parser looks into.
    let mut info = VideoInfoRaw::new();
    info.parse(format).ok()?;
    let max = info.max_framerate();
    if max.num == 0 {
        return None;
    }
    NonZeroU32::new(max.num.checked_div(max.denom)?.max(1))
}

/// The buffers: exactly `count` of them, of `layout`'s planes, in its kind of memory.
pub(crate) fn buffers(layout: &BufferLayout, count: usize) -> Vec<u8> {
    let count = i32::try_from(count).unwrap_or(i32::MAX);
    let (blocks, data_type, size, stride) = match layout {
        BufferLayout::Shm(shm) => (
            1,
            sys::SPA_DATA_MemFd,
            i32::try_from(shm.len()).unwrap_or(i32::MAX),
            shm.stride as i32,
        ),
        BufferLayout::Dmabuf(dmabuf) => (
            dmabuf.planes.len() as i32,
            sys::SPA_DATA_DmaBuf,
            0,
            dmabuf.planes.first().map_or(0, |plane| plane.stride as i32),
        ),
    };
    serialize(Object {
        type_: SpaTypes::ObjectParamBuffers.as_raw(),
        id: ParamType::Buffers.as_raw(),
        properties: vec![
            property(sys::SPA_PARAM_BUFFERS_buffers, Value::Int(count)),
            property(sys::SPA_PARAM_BUFFERS_blocks, Value::Int(blocks)),
            property(sys::SPA_PARAM_BUFFERS_size, Value::Int(size)),
            property(sys::SPA_PARAM_BUFFERS_stride, Value::Int(stride)),
            property(sys::SPA_PARAM_BUFFERS_dataType, Value::Int(1 << data_type)),
        ],
    })
}

/// A meta every buffer carries: `kind` (`SPA_META_*`) of `size` bytes.
pub(crate) fn meta(kind: u32, size: usize) -> Vec<u8> {
    serialize(Object {
        type_: SpaTypes::ObjectParamMeta.as_raw(),
        id: ParamType::Meta.as_raw(),
        properties: vec![
            property(sys::SPA_PARAM_META_type, Value::Id(Id(kind))),
            property(
                sys::SPA_PARAM_META_size,
                Value::Int(i32::try_from(size).unwrap_or(i32::MAX)),
            ),
        ],
    })
}

/// Reads `pod` back, for tests.
#[cfg(test)]
pub(crate) fn read(pod: &[u8]) -> Object {
    use pipewire::spa::pod::deserialize::PodDeserializer;
    match PodDeserializer::deserialize_any_from(pod) {
        Ok((_, Value::Object(object))) => object,
        other => panic!("not an object: {other:?}"),
    }
}
