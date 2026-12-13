//! `waycast --pipewire` built with `kwin` on a private headless KWin (no
//! ext-image-copy-capture) with a private PipeWire daemon in its runtime directory: KWin
//! makes the stream (zkde_screencast) and waycast passes its node on. Skips without
//! `pipewire` or `pw-cli`, and without KWin (`waycapture_kwin::testing`).
#![cfg(feature = "kwin")]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

use waycapture_kwin::kwin_or_skip;
use waycapture_kwin::testing::{KWin, wait_for};

/// A child killed on drop.
struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn installed(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

/// A private PipeWire daemon in `kwin`'s runtime directory, where KWin looks for it.
fn pipewire(kwin: &KWin) -> Killed {
    let runtime = kwin.runtime();
    let child = Command::new("pipewire")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", &runtime)
        .env("XDG_RUNTIME_DIR", &runtime)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start pipewire");
    wait_for("the PipeWire socket", || {
        runtime.join("pipewire-0").exists().then_some(())
    });
    Killed(child)
}

/// The ids of the PipeWire daemon's nodes.
fn nodes(kwin: &KWin) -> String {
    let runtime = kwin.runtime();
    let out = Command::new("pw-cli")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("XDG_RUNTIME_DIR", &runtime)
        .args(["ls", "Node"])
        .output()
        .expect("run pw-cli");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Runs `waycast --pipewire` with `args` and returns it with the node id it printed.
fn waycast(kwin: &KWin, args: &[&str]) -> (Killed, u32) {
    let mut child = Killed(
        kwin.command(env!("CARGO_BIN_EXE_waycast"))
            .arg("--pipewire")
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("run waycast"),
    );
    let mut line = String::new();
    BufReader::new(child.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let node = line.trim().parse().expect("a node id on the first line");
    (child, node)
}

#[test]
fn kwin_s_stream_of_an_output_and_of_a_region_is_passed_on() {
    if !installed("pipewire") || !installed("pw-cli") {
        eprintln!("skipped: no pipewire or pw-cli");
        return;
    }
    let kwin = kwin_or_skip!();
    let _daemon = pipewire(&kwin);
    for args in [&["-o", "Virtual-0"][..], &["-G", "10,20 300x200", "-c"][..]] {
        let (waycast, node) = waycast(&kwin, args);
        assert!(
            nodes(&kwin).contains(&format!("id {node},")),
            "node {node} isn't the daemon's: {}",
            nodes(&kwin)
        );
        drop(waycast);
    }
}

#[test]
fn an_unknown_output_fails() {
    let kwin = kwin_or_skip!();
    let out = kwin
        .command(env!("CARGO_BIN_EXE_waycast"))
        .args(["--pipewire", "-o", "NOPE-9"])
        .output()
        .expect("run waycast");
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("NOPE-9"));
}

/// Regression: KWin streamed a region on no output (transparent frames) and waycast
/// printed its node, where other compositors fail with exit code 1.
#[test]
fn a_region_off_every_output_fails_with_exit_code_1() {
    if !installed("pipewire") || !installed("pw-cli") {
        eprintln!("skipped: no pipewire or pw-cli");
        return;
    }
    let kwin = kwin_or_skip!();
    let _daemon = pipewire(&kwin);
    let mut child = Killed(
        kwin.command(env!("CARGO_BIN_EXE_waycast"))
            .args(["--pipewire", "-G", "5000,5000 100x100"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run waycast"),
    );
    // A node id here is the bug: KWin made the stream.
    let mut line = String::new();
    BufReader::new(child.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line, "", "no node");
    let status = child.0.wait().expect("wait for waycast");
    let mut stderr = String::new();
    std::io::Read::read_to_string(&mut child.0.stderr.take().unwrap(), &mut stderr).unwrap();
    assert_eq!(status.code(), Some(1));
    assert!(stderr.contains("misses every output"), "{stderr}");
}

/// Regression: raw frames on KWin failed naming only the missing protocol, not that KWin
/// streams with `--pipewire`.
#[test]
fn raw_frames_point_to_pipewire() {
    let kwin = kwin_or_skip!();
    for args in [&[][..], &["--print-format"][..]] {
        let out = kwin
            .command(env!("CARGO_BIN_EXE_waycast"))
            .args(args)
            .output()
            .expect("run waycast");
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(out.stdout, b"");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("ext_image_copy_capture_manager_v1")
                && stderr.contains("on KDE, KWin streams only with --pipewire"),
            "{stderr}"
        );
    }
}
