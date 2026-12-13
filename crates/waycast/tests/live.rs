//! End-to-end tests of the `waycast` binary against a private headless sway
//! (`waycapture_wayland::testing`). Never touches the desktop session.

use std::io::Read;
use std::process::{Command, Output, Stdio};

use waycapture_wayland::sway_or_skip;
use waycapture_wayland::testing::{self, ONE, Sway};

fn waycast(sway: &Sway, home: &std::path::Path) -> Command {
    sway.command(env!("CARGO_BIN_EXE_waycast"), home)
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

fn run(sway: &Sway, args: &[&str]) -> Output {
    let (_home, home) = testing::temp_home();
    waycast(sway, &home)
        .args(args)
        .output()
        .expect("run waycast")
}

/// Starts raw streaming with `args`, reads `count` frames of `len` bytes, then closes
/// stdout: waycast must end with exit code 0.
fn frames(sway: &Sway, args: &[&str], len: usize, count: usize) -> Vec<Vec<u8>> {
    let (_home, home) = testing::temp_home();
    let mut child = waycast(sway, &home)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run waycast");
    let mut stdout = child.stdout.take().unwrap();
    let frames = (0..count)
        .map(|_| {
            let mut frame = vec![0; len];
            stdout.read_exact(&mut frame).expect("a whole frame");
            frame
        })
        .collect();
    drop(stdout);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "", "nothing but errors on stderr");
    frames
}

#[test]
fn the_format_line_is_size_ffmpeg_name_and_rate() {
    let sway = sway_or_skip!(ONE);
    let out = run(&sway, &["--print-format", "--fps", "25"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let line = text(&out.stdout);
    let fields: Vec<&str> = line.trim_end().split(' ').collect();
    assert_eq!(fields.len(), 3, "{line:?}");
    assert_eq!(fields[0], "1280x720");
    assert!(
        ["bgr0", "bgra", "rgb0", "rgba"].contains(&fields[1]),
        "{line:?}"
    );
    assert_eq!(fields[2], "25");
}

#[test]
fn raw_frames_are_the_screen_s_pixels_and_repeat_while_nothing_changes() {
    let sway = sway_or_skip!(ONE);
    // The harness window is 0x808080 gray, tiled over the output.
    let _window = sway.window("waycast.test", "gray");
    let frames = frames(&sway, &["--fps", "60"], 1280 * 720 * 4, 3);
    let middle = (360 * 1280 + 640) * 4;
    assert_eq!(&frames[0][middle..middle + 3], [0x80, 0x80, 0x80]);
    assert_eq!(
        frames[1], frames[0],
        "an unchanged screen repeats the frame"
    );
    assert_eq!(frames[2], frames[0]);
}

#[test]
fn a_region_streams_its_rows_only() {
    let sway = sway_or_skip!(ONE);
    let _window = sway.window("waycast.test", "gray");
    let out = run(&sway, &["--print-format", "-G", "640,360 4x2"]);
    assert!(
        text(&out.stdout).starts_with("4x2 "),
        "{}",
        text(&out.stdout)
    );
    let frames = frames(&sway, &["-G", "640,360 4x2"], 4 * 2 * 4, 1);
    for pixel in frames[0].chunks(4) {
        assert_eq!(&pixel[..3], [0x80, 0x80, 0x80]);
    }
}

#[test]
fn a_region_off_the_output_fails_with_exit_code_1() {
    let sway = sway_or_skip!(ONE);
    let out = run(&sway, &["-G", "5000,5000 10x10"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("misses"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stdout), "");
}

#[test]
fn an_unknown_output_fails_with_exit_code_1() {
    let sway = sway_or_skip!(ONE);
    let out = run(&sway, &["-o", "NOPE-1", "--print-format"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("NOPE-1"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn a_bad_geometry_exits_2() {
    let sway = sway_or_skip!(ONE);
    let out = run(&sway, &["-G", "nope"]);
    assert_eq!(out.status.code(), Some(2));
}

/// The identifier sway gives the window with `app_id`.
fn identifier(sway: &Sway, app_id: &str) -> String {
    sway.wayshot()
        .get_all_toplevels()
        .iter()
        .find(|t| t.app_id == app_id)
        .expect("the window")
        .identifier
        .clone()
}

#[test]
fn a_window_streams_at_its_own_size() {
    let sway = sway_or_skip!(ONE);
    let window = sway.window("waycast.window", "gray");
    let id = identifier(&sway, "waycast.window");
    let (width, height) = window.size();
    let out = run(&sway, &["--toplevel", &id, "--print-format"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).starts_with(&format!("{width}x{height} ")),
        "{}",
        text(&out.stdout)
    );
    let len = (width * height * 4) as usize;
    let frames = frames(&sway, &["--toplevel", &id], len, 1);
    let middle = ((height / 2 * width + width / 2) * 4) as usize;
    assert_eq!(&frames[0][middle..middle + 3], [0x80, 0x80, 0x80]);
}

#[test]
fn an_unknown_window_fails_with_exit_code_1() {
    let sway = sway_or_skip!(ONE);
    let out = run(&sway, &["--toplevel", "no-such-window", "--print-format"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("no-such-window"),
        "{}",
        text(&out.stderr)
    );
}
