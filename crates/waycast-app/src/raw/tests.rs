use std::os::fd::AsFd;

use waycast_core::{PixelFormat, Position, ShmLayout, Size};

use super::*;

fn memfd(bytes: &[u8]) -> OwnedFd {
    let fd = rustix::fs::memfd_create("test", rustix::fs::MemfdFlags::CLOEXEC).unwrap();
    rustix::io::pwrite(&fd, bytes, 0).unwrap();
    fd
}

/// 2x2 XRGB pixels in 12-byte rows: 4 bytes of padding each.
fn layout() -> BufferLayout {
    BufferLayout::Shm(ShmLayout {
        size: Size::from((2, 2)),
        stride: 12,
        format: PixelFormat::Xrgb8888,
    })
}

fn fps() -> NonZeroU32 {
    NonZeroU32::new(30).unwrap()
}

fn started(fds: &[OwnedFd], crop: Option<Region>) -> RawSink<Vec<u8>> {
    let layout = layout();
    let buffers: Vec<SinkBuffer<'_>> = fds
        .iter()
        .map(|fd| SinkBuffer {
            layout: &layout,
            fds: vec![fd.as_fd()],
        })
        .collect();
    let mut sink = RawSink::new(Vec::new());
    sink.start(fps(), crop, &buffers).unwrap();
    sink
}

#[test]
fn a_frame_is_its_rows_without_the_padding() {
    let bytes: Vec<u8> = (0..24).collect();
    let fds = [memfd(&bytes)];
    let mut sink = started(&fds, None);
    assert_eq!(sink.pacing(), Pacing::Constant);
    sink.frame(0, &[]).unwrap();
    assert_eq!(sink.out, [&bytes[0..8], &bytes[12..20]].concat());
}

#[test]
fn the_crop_keeps_its_rows_only() {
    let bytes: Vec<u8> = (0..24).collect();
    let fds = [memfd(&bytes)];
    let crop = Region {
        position: Position { x: 1, y: 1 },
        size: Size::from((1, 1)),
    };
    let mut sink = started(&fds, Some(crop));
    sink.frame(0, &[]).unwrap();
    assert_eq!(sink.out, &bytes[16..20]);
}

#[test]
fn a_repeat_writes_the_frame_read_even_after_the_buffer_changed() {
    let fds = [memfd(&[1; 24]), memfd(&[2; 24])];
    let mut sink = started(&fds, None);
    assert_eq!(sink.next_buffer().unwrap(), Some(0));
    sink.frame(0, &[]).unwrap();
    // The compositor writes buffer 0 again only after it was handed out; the repeat of
    // frame 0 meanwhile is the bytes read.
    rustix::io::pwrite(&fds[0], &[9; 24], 0).unwrap();
    sink.frame(0, &[]).unwrap();
    assert_eq!(sink.out, [1; 32], "two writes of frame 0");
}

#[test]
fn buffers_are_handed_out_in_turn() {
    let fds = [memfd(&[0; 24]), memfd(&[0; 24])];
    let mut sink = started(&fds, None);
    let turns: Vec<_> = (0..4).map(|_| sink.next_buffer().unwrap()).collect();
    assert_eq!(turns, [Some(0), Some(1), Some(0), Some(1)]);
}

#[test]
fn a_frame_in_the_buffer_handed_out_is_read_again() {
    let fds = [memfd(&[1; 24])];
    let mut sink = started(&fds, None);
    sink.frame(0, &[]).unwrap();
    assert_eq!(sink.next_buffer().unwrap(), Some(0));
    rustix::io::pwrite(&fds[0], &[2; 24], 0).unwrap();
    sink.frame(0, &[]).unwrap();
    assert_eq!(&sink.out[16..], [2; 16]);
}

#[test]
fn a_dmabuf_without_a_gpu_backend_is_an_error() {
    let layout = BufferLayout::Dmabuf(waycast_core::DmabufLayout {
        size: Size::from((2, 2)),
        fourcc: 0,
        modifier: 0,
        planes: vec![],
    });
    let fd = memfd(&[0; 4]);
    let mut sink = RawSink::new(Vec::new());
    sink.start(
        fps(),
        None,
        &[SinkBuffer {
            layout: &layout,
            fds: vec![fd.as_fd()],
        }],
    )
    .unwrap();
    let error = sink.frame(0, &[]).unwrap_err().to_string();
    assert!(
        error.ends_with(": reading a dmabuf back needs a GPU backend"),
        "{error}"
    );
}

#[test]
fn a_closed_pipe_is_the_writer_s_error() {
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let layout = layout();
    let fd = memfd(&[0; 24]);
    let mut sink = RawSink::new(Closed);
    sink.start(
        fps(),
        None,
        &[SinkBuffer {
            layout: &layout,
            fds: vec![fd.as_fd()],
        }],
    )
    .unwrap();
    let err = sink.frame(0, &[]).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::BrokenPipe);
}
