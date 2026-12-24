//! The sink against a private PipeWire daemon ([`crate::testing`]), with memfds standing in
//! for a capture session's buffers.

use std::num::NonZeroU32;
use std::os::fd::{AsFd, OwnedFd};

use crate::testing::{Consumer, wait_for};
use crate::{Error, PipeWireSink, pipewire_or_skip};
use pipewire::spa::sys::{SPA_DATA_DmaBuf, SPA_DATA_MemFd};
use waycast_core::{
    BufferLayout, DmabufLayout, FrameSink, Pacing, PixelFormat, Plane, Position, Region, ShmLayout,
    SinkBuffer, Size,
};

fn memfd(bytes: &[u8]) -> OwnedFd {
    let fd = rustix::fs::memfd_create("test", rustix::fs::MemfdFlags::CLOEXEC).unwrap();
    rustix::io::pwrite(&fd, bytes, 0).unwrap();
    fd
}

fn layout() -> BufferLayout {
    BufferLayout::Shm(ShmLayout {
        size: Size::from((4, 2)),
        stride: 16,
        format: PixelFormat::Xrgb8888,
    })
}

fn fps() -> NonZeroU32 {
    NonZeroU32::new(60).unwrap()
}

#[test]
fn shm_frames_reach_a_consumer_untouched_with_the_crop() {
    let pipewire = pipewire_or_skip!();
    let layout = layout();
    let contents = [[0x11u8; 32], [0x22u8; 32]];
    let fds: Vec<OwnedFd> = contents.iter().map(|c| memfd(c)).collect();
    let buffers: Vec<SinkBuffer<'_>> = fds
        .iter()
        .map(|fd| SinkBuffer {
            layout: &layout,
            fds: vec![fd.as_fd()],
        })
        .collect();
    let crop = Region {
        position: Position { x: 1, y: 0 },
        size: Size::from((2, 2)),
    };
    let mut sink = PipeWireSink::new().with_remote(pipewire.socket());
    assert_eq!(sink.pacing(), Pacing::Capped);
    sink.start(fps(), Some(crop), &buffers).expect("start");
    let node = sink.node_id().expect("a node id");
    let consumer = Consumer::connect(&pipewire, node, &layout, PixelFormat::Xrgb8888, fps());

    for _ in 0..3 {
        let index = wait_for(|| sink.next_buffer().expect("the stream"));
        sink.frame(index, &[]).expect("send");
        let got = consumer.next().expect("a frame");
        assert_eq!(got.data_type, SPA_DATA_MemFd);
        assert_eq!(got.stride, 16);
        assert_eq!(got.bytes.as_deref(), Some(&contents[index][..]));
        assert_eq!(got.crop, Some((1, 0, 2, 2)));
    }
}

#[test]
fn frames_before_start_are_an_error() {
    let mut sink = PipeWireSink::new();
    assert_eq!(sink.next_buffer(), Err(Error::NotRunning));
    assert_eq!(sink.frame(0, &[]), Err(Error::NotRunning));
    assert_eq!(sink.node_id(), None);
}

#[test]
fn starting_without_buffers_is_an_error() {
    let mut sink = PipeWireSink::new();
    assert!(matches!(
        sink.start(fps(), None, &[]),
        Err(Error::Buffers(_))
    ));
}

#[test]
fn a_missing_daemon_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let layout = layout();
    let fd = memfd(&[0; 32]);
    let buffers = [SinkBuffer {
        layout: &layout,
        fds: vec![fd.as_fd()],
    }];
    let mut sink = PipeWireSink::new().with_remote(dir.path().join("pipewire-0"));
    assert!(matches!(
        sink.start(fps(), None, &buffers),
        Err(Error::PipeWire(_))
    ));
}

/// Regression test: a frame sent while the stream was paused (a consumer pausing, or
/// settling its format after linking) went into the paused graph and was lost; on a still
/// screen, the only frame. It must reach the consumer once the stream streams again.
#[test]
fn a_frame_sent_while_paused_arrives_when_the_stream_resumes() {
    let pipewire = pipewire_or_skip!();
    let layout = layout();
    let contents = [[0x11u8; 32], [0x22u8; 32]];
    let fds: Vec<OwnedFd> = contents.iter().map(|c| memfd(c)).collect();
    let buffers: Vec<SinkBuffer<'_>> = fds
        .iter()
        .map(|fd| SinkBuffer {
            layout: &layout,
            fds: vec![fd.as_fd()],
        })
        .collect();
    let mut sink = PipeWireSink::new().with_remote(pipewire.socket());
    sink.start(fps(), None, &buffers).expect("start");
    let node = sink.node_id().expect("a node id");
    let consumer = Consumer::connect(&pipewire, node, &layout, PixelFormat::Xrgb8888, fps());
    let first = wait_for(|| sink.next_buffer().expect("the stream"));
    sink.frame(first, &[]).expect("send");
    consumer.next().expect("the first frame");

    consumer.set_active(false);
    wait_for(|| (!sink.streaming().expect("the stream")).then_some(()));
    let paused = wait_for(|| sink.next_buffer().expect("the stream"));
    sink.frame(paused, &[]).expect("send");
    consumer.set_active(true);
    let got = consumer.next().expect("the frame sent while paused");
    assert_eq!(got.bytes.as_deref(), Some(&contents[paused][..]));
}

/// Regression test: the graph pauses and restarts as a consumer links, and a frame sent
/// just before was lost (or left in flight, with no graph run to take it): on a still
/// screen, the only frame, so the consumer got none. The last frame goes again when the
/// stream restarts.
#[test]
fn the_last_frame_goes_again_when_the_stream_restarts() {
    let pipewire = pipewire_or_skip!();
    let layout = layout();
    let contents = [[0x11u8; 32], [0x22u8; 32]];
    let fds: Vec<OwnedFd> = contents.iter().map(|c| memfd(c)).collect();
    let buffers: Vec<SinkBuffer<'_>> = fds
        .iter()
        .map(|fd| SinkBuffer {
            layout: &layout,
            fds: vec![fd.as_fd()],
        })
        .collect();
    let mut sink = PipeWireSink::new().with_remote(pipewire.socket());
    sink.start(fps(), None, &buffers).expect("start");
    let node = sink.node_id().expect("a node id");
    let consumer = Consumer::connect(&pipewire, node, &layout, PixelFormat::Xrgb8888, fps());
    let first = wait_for(|| sink.next_buffer().expect("the stream"));
    sink.frame(first, &[]).expect("send");
    consumer.next().expect("the first frame");

    consumer.set_active(false);
    wait_for(|| (!sink.streaming().expect("the stream")).then_some(()));
    consumer.set_active(true);
    let got = consumer.next().expect("the last frame again");
    assert_eq!(got.bytes.as_deref(), Some(&contents[first][..]));
    // Its buffer stays kept for the next restart; the other is free to capture into.
    let next = wait_for(|| sink.next_buffer().expect("the stream"));
    assert_ne!(next, first);
}

/// A tiled dmabuf's layout; a memfd stands in for its memory, which nothing here reads.
fn tiled() -> BufferLayout {
    BufferLayout::Dmabuf(DmabufLayout {
        size: Size::from((4, 2)),
        fourcc: u32::from_le_bytes(*b"XR24"),
        modifier: 0x0200_0000_0008_2305,
        planes: vec![Plane {
            offset: 0,
            stride: 16,
        }],
    })
}

/// Regression test: with dmabufs, the stream offered only their format, so a consumer that
/// can't import their modifier (isocast, a plain `pipewiresrc`) failed with "no more input
/// formats". Each consumer gets the kind of memory it takes, also one after the other.
#[test]
fn a_consumer_gets_the_kind_of_memory_it_takes() {
    let pipewire = pipewire_or_skip!();
    let (tiled, shm) = (tiled(), layout());
    let contents = [[0x11u8; 32], [0x22u8; 32], [0x33u8; 32], [0x44u8; 32]];
    let fds: Vec<OwnedFd> = contents.iter().map(|c| memfd(c)).collect();
    let buffers: Vec<SinkBuffer<'_>> = fds
        .iter()
        .zip([&tiled, &tiled, &shm, &shm])
        .map(|(fd, layout)| SinkBuffer {
            layout,
            fds: vec![fd.as_fd()],
        })
        .collect();
    let mut sink = PipeWireSink::new().with_remote(pipewire.socket());
    sink.start(fps(), None, &buffers).expect("start");
    let node = sink.node_id().expect("a node id");

    for (layout, data_type, indices) in [
        (&shm, SPA_DATA_MemFd, 2..4),
        (&tiled, SPA_DATA_DmaBuf, 0..2),
        (&shm, SPA_DATA_MemFd, 2..4),
    ] {
        let consumer = Consumer::connect(&pipewire, node, layout, PixelFormat::Xrgb8888, fps());
        // A buffer of the format before may still come until the new one is settled.
        let index = wait_for(|| {
            sink.next_buffer()
                .expect("the stream")
                .filter(|index| indices.contains(index))
        });
        sink.frame(index, &[]).expect("send");
        let got = consumer.next().expect("a frame");
        assert_eq!(got.data_type, data_type);
        if data_type == SPA_DATA_MemFd {
            assert_eq!(got.bytes.as_deref(), Some(&contents[index][..]));
        }
    }
}

/// Regression test: the stream offered exactly its own rate as the highest, so a consumer
/// that wants exactly another (isocast: its project's) failed with "no more input formats".
/// The sink says what rate the consumer takes.
#[test]
fn a_consumer_gets_the_highest_rate_it_asks_for() {
    let pipewire = pipewire_or_skip!();
    let layout = layout();
    let fds = [memfd(&[0x11; 32]), memfd(&[0x22; 32])];
    let buffers: Vec<SinkBuffer<'_>> = fds
        .iter()
        .map(|fd| SinkBuffer {
            layout: &layout,
            fds: vec![fd.as_fd()],
        })
        .collect();
    for wanted in [24, 144] {
        let wanted = NonZeroU32::new(wanted).unwrap();
        let mut sink = PipeWireSink::new().with_remote(pipewire.socket());
        sink.start(fps(), None, &buffers).expect("start");
        assert_eq!(sink.max_fps(), None, "no consumer yet");
        let node = sink.node_id().expect("a node id");
        let consumer = Consumer::connect(&pipewire, node, &layout, PixelFormat::Xrgb8888, wanted);
        let index = wait_for(|| sink.next_buffer().expect("the stream"));
        assert_eq!(sink.max_fps(), Some(wanted));
        sink.frame(index, &[]).expect("send");
        consumer.next().expect("a frame");
    }
}
