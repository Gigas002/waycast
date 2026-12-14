//! The capture session on a private headless sway (`waycapture_wayland::testing`).

use std::os::fd::BorrowedFd;

use waycapture_wayland::testing::{ONE, Sway};
use waycapture_wayland::{CaptureConnection, sway_or_skip};
use waycast_core::{BufferLayout, PixelFormat, Size, format};
use waycast_wayland::{Error, Session, Source};

fn session(capture: &CaptureConnection) -> Session {
    let output = capture.get_all_outputs()[0].clone();
    Session::new(capture, Source::Output(&output), false).expect("session")
}

/// The bytes of a shm buffer's memfd.
fn bytes(fd: BorrowedFd<'_>, len: usize) -> Vec<u8> {
    let mut data = vec![0; len];
    let n = rustix::io::pread(fd, &mut data, 0).expect("read the memfd");
    assert_eq!(n, len);
    data
}

/// The first shm format the compositor offers.
fn shm_format(session: &Session) -> PixelFormat {
    session.constraints().shm_formats[0]
}

#[test]
fn a_session_announces_the_output_s_size_and_shm_formats() {
    let sway = sway_or_skip!(ONE);
    let capture = sway.capture();
    let session = session(&capture);
    let constraints = session.constraints();
    assert_eq!(constraints.size, Size::from((1280, 720)));
    assert!(!constraints.shm_formats.is_empty(), "{constraints:?}");
}

/// Captures into buffer `index` and waits for the frame.
fn frame(session: &mut Session, index: usize) -> waycast_wayland::Captured {
    session.capture(index);
    session
        .next_frame(None)
        .expect("a frame")
        .expect("no deadline")
}

#[test]
fn frames_come_into_the_buffer_asked_for_with_their_damage() {
    let sway: Sway = sway_or_skip!(ONE);
    let capture = sway.capture();
    let mut session = session(&capture);
    let format = shm_format(&session);
    session.allocate_shm(format, 2).expect("buffers");
    assert_eq!(session.buffers().len(), 2);

    let first = frame(&mut session, 0);
    assert_eq!(first.index, 0);
    assert!(!first.damage.is_empty(), "the first frame is all new");

    // The next frame waits for a change: a window filled with 0x80.
    session.capture(1);
    let _window = sway.window("waycast-test", "waycast");
    let second = session.next_frame(None).expect("a frame").expect("one");
    assert_eq!(second.index, 1);
    assert!(!second.damage.is_empty(), "the window is damage");

    let BufferLayout::Shm(layout) = session.layout(1).unwrap().clone() else {
        panic!("shm");
    };
    let data = bytes(session.buffers()[1].fds[0], layout.len());
    let bpp = format::bytes_per_pixel(layout.format) as usize;
    let middle = (layout.size.height as usize / 2) * layout.stride as usize
        + (layout.size.width as usize / 2) * bpp;
    assert_eq!(&data[middle..middle + 3], [0x80, 0x80, 0x80], "the window");
}

#[test]
fn a_format_the_compositor_does_not_accept_is_an_error() {
    let sway = sway_or_skip!(ONE);
    let capture = sway.capture();
    let mut session = session(&capture);
    let Some(missing) = format::ALL
        .into_iter()
        .find(|f| !session.constraints().shm_formats.contains(f))
    else {
        return; // this compositor accepts every format waycast knows
    };
    assert!(matches!(
        session.allocate_shm(missing, 1),
        Err(Error::NoShmFormat(name)) if name == format!("{missing:?}")
    ));
}

#[cfg(feature = "dmabuf")]
#[test]
fn frames_come_into_gpu_buffers_on_a_gpu_sway() {
    let sway = waycapture_wayland::sway_gpu_or_skip!(ONE);
    let mut capture = sway.capture();
    assert!(capture.use_compositor_dmabuf().expect("the device"));
    let mut session = session(&capture);
    session.allocate_dmabuf(&capture, 2).expect("GPU buffers");
    let BufferLayout::Dmabuf(layout) = session.layout(0).unwrap().clone() else {
        panic!("dmabuf");
    };
    assert_eq!(layout.size, Size::from((1280, 720)));
    assert_eq!(session.buffers()[0].fds.len(), layout.planes.len());
    assert_eq!(frame(&mut session, 0).index, 0);
    session.capture(1);
    let _window = sway.window("waycast-test", "waycast");
    assert_eq!(session.next_frame(None).unwrap().unwrap().index, 1);
}

/// Regression test: each session bound a new `wl_shm` (version 1 has no destructor, so it
/// stayed until the connection closed) instead of the connection's. A child under
/// `WAYLAND_DEBUG=1` starts two sessions with shm buffers; the binds are counted.
#[test]
fn sessions_use_the_connection_s_wl_shm() {
    let sway = sway_or_skip!(ONE);
    let exe = std::env::current_exe().expect("test executable path");
    let out = std::process::Command::new(exe)
        .args(["--exact", "two_shm_sessions", "--ignored", "--nocapture"])
        .env("WAYLAND_DEBUG", "1")
        .env("XDG_RUNTIME_DIR", sway.runtime_dir())
        .env("WAYLAND_DISPLAY", &sway.display)
        .output()
        .expect("spawn the child");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "child failed:\n{stderr}");
    let binds = stderr
        .lines()
        .filter(|l| {
            l.contains(" -> wl_registry#") && l.contains(".bind(") && l.contains("\"wl_shm\"")
        })
        .count();
    assert_eq!(binds, 1, "wl_shm bound {binds} times");
}

#[test]
#[ignore = "helper run by sessions_use_the_connection_s_wl_shm"]
fn two_shm_sessions() {
    let capture = CaptureConnection::new().expect("connect to the private sway");
    for _ in 0..2 {
        let mut session = session(&capture);
        let format = shm_format(&session);
        session.allocate_shm(format, 1).expect("shm buffers");
        frame(&mut session, 0);
    }
}

#[test]
fn a_window_s_session_has_the_window_s_size() {
    let sway = sway_or_skip!(ONE);
    let window = sway.window("waycast.session", "gray");
    let capture = sway.capture();
    let toplevel = capture
        .get_all_toplevels()
        .iter()
        .find(|t| t.app_id == "waycast.session")
        .expect("the window")
        .clone();
    let session = Session::new(&capture, Source::Toplevel(&toplevel), false).expect("session");
    assert_eq!(session.constraints().size, Size::from(window.size()));
}
