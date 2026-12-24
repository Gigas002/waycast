//! `waycast --pipewire` end to end: a private headless sway, a private PipeWire daemon and
//! GStreamer's `pipewiresrc` as the consumer, linked with `pw-link` (there is no session
//! manager). Skips when `pipewire`, `pw-link`, `pw-dump` or `gst-launch-1.0` is missing.
#![cfg(feature = "pipewire")]

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use waycapture_wayland::testing::{self, ONE, Sway};

/// Whether `program` runs.
fn installed(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

/// Polls `f` until it returns `Some`, for up to 10 seconds.
fn wait_for<T>(mut f: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(value) = f() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A child killed on drop.
struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A private PipeWire daemon with its runtime directory in `dir`.
fn pipewire(dir: &Path) -> Killed {
    let child = Command::new("pipewire")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", dir)
        .env("XDG_RUNTIME_DIR", dir)
        .env("PIPEWIRE_RUNTIME_DIR", dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start pipewire");
    wait_for(|| dir.join("pipewire-0").exists().then_some(()));
    Killed(child)
}

fn pw(program: &str, dir: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", dir)
        .env("XDG_RUNTIME_DIR", dir)
        .env("PIPEWIRE_RUNTIME_DIR", dir);
    command
}

/// `(id, "node:port")` of the ports `pw-link` lists with `flag` (`-o` or `-i`).
fn ports(dir: &Path, flag: &str) -> Vec<(u32, String)> {
    let out = pw("pw-link", dir).args([flag, "-I"]).output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            Some((parts.next()?.parse().ok()?, parts.next()?.to_owned()))
        })
        .collect()
}

/// A private PipeWire daemon and `waycast --pipewire` streaming to it from `sway`.
struct Streaming {
    _waycast: Killed,
    _daemon: Killed,
    runtime: std::path::PathBuf,
    node: u32,
}

/// Starts a PipeWire daemon and `waycast --pipewire ARGS` in `home`, and reads the node id
/// it prints.
fn stream(sway: &Sway, home: &Path, args: &[&str]) -> Streaming {
    let runtime = home.join("pipewire");
    std::fs::create_dir(&runtime).unwrap();
    let daemon = pipewire(&runtime);
    let mut waycast = sway.command(env!("CARGO_BIN_EXE_waycast"), home);
    waycast
        .env("PIPEWIRE_RUNTIME_DIR", &runtime)
        .arg("--pipewire")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut waycast = Killed(waycast.spawn().expect("run waycast"));
    let mut line = String::new();
    BufReader::new(waycast.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let node: u32 = line.trim().parse().expect("a node id on the first line");
    Streaming {
        _waycast: waycast,
        _daemon: daemon,
        runtime,
        node,
    }
}

/// Has `pipewiresrc` take one buffer from `streaming` (a still screen sends one frame:
/// PipeWire gets each change) and returns what `gst-launch-1.0 -v` printed.
fn consume(streaming: &Streaming) -> String {
    consume_as(streaming, "ANY")
}

/// [`consume`], for a consumer that takes only `caps`.
fn consume_as(streaming: &Streaming, caps: &str) -> String {
    let runtime = &streaming.runtime;
    let gst = pw("gst-launch-1.0", runtime)
        .args([
            "-v",
            "pipewiresrc",
            "autoconnect=false",
            "num-buffers=1",
            "!",
            caps,
            "!",
            "fakesink",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run gst-launch-1.0");
    let gst = Killed(gst);
    let output = wait_for(|| {
        ports(runtime, "-o")
            .into_iter()
            .find(|(_, name)| name.starts_with("waycast:"))
    });
    let input = wait_for(|| {
        ports(runtime, "-i")
            .into_iter()
            .find(|(_, name)| !name.starts_with("waycast:"))
    });
    let linked = pw("pw-link", runtime)
        .args([output.0.to_string(), input.0.to_string()])
        .status()
        .unwrap();
    assert!(linked.success(), "pw-link {output:?} {input:?}");
    let (ok, text) = wait_for_exit(gst);
    assert!(ok, "pipewiresrc got a buffer:\n{text}");
    text
}

/// Waits up to 10 seconds for `child` to exit, killing it then: whether it succeeded, and
/// what it printed.
fn wait_for_exit(mut child: Killed) -> (bool, String) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() >= deadline {
            let _ = child.0.kill();
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let mut text = String::new();
    if let Some(mut pipe) = child.0.stdout.take() {
        let _ = std::io::Read::read_to_string(&mut pipe, &mut text);
    }
    if let Some(mut pipe) = child.0.stderr.take() {
        let _ = std::io::Read::read_to_string(&mut pipe, &mut text);
    }
    (status.is_some_and(|s| s.success()), text)
}

fn tools_or_skip() -> bool {
    let ok = ["pipewire", "pw-link", "pw-dump", "gst-launch-1.0"]
        .iter()
        .all(|p| installed(p));
    if !ok {
        eprintln!("skipped: pipewire, pw-link, pw-dump or gst-launch-1.0 missing");
    }
    ok
}

#[test]
fn shared_memory_frames_reach_a_pipewire_consumer() {
    if !tools_or_skip() {
        return;
    }
    let sway = waycapture_wayland::sway_or_skip!(ONE);
    let (_home, home) = testing::temp_home();
    let streaming = stream(&sway, &home, &[]);
    assert!(streaming.node > 0);
    let caps = consume(&streaming);
    assert!(caps.contains("width=(int)1280"), "{caps}");
}

#[test]
fn on_a_gpu_the_stream_offers_the_compositor_s_dmabufs() {
    if !tools_or_skip() {
        return;
    }
    let sway = waycapture_wayland::sway_gpu_or_skip!(ONE);
    let (_home, home) = testing::temp_home();
    let streaming = stream(&sway, &home, &[]);
    // The format carries the GPU buffers' DRM modifier: they go out as they are (a
    // consumer that imports dmabufs takes them; `waycast-pipewire`'s tests check that).
    let dump = pw("pw-dump", &streaming.runtime)
        .arg(streaming.node.to_string())
        .output()
        .unwrap();
    let dump = String::from_utf8_lossy(&dump.stdout);
    assert!(dump.contains("\"modifier\""), "{dump}");
}

/// Regression test: on a GPU the stream offered only dmabufs, and a consumer that takes
/// frames in system memory failed with "no more input formats".
#[test]
fn on_a_gpu_a_consumer_without_dmabufs_gets_shared_memory() {
    if !tools_or_skip() {
        return;
    }
    let sway = waycapture_wayland::sway_gpu_or_skip!(ONE);
    let (_home, home) = testing::temp_home();
    let streaming = stream(&sway, &home, &[]);
    let caps = consume_as(&streaming, "video/x-raw");
    assert!(caps.contains("width=(int)1280"), "{caps}");
}

#[test]
fn a_window_s_frames_reach_a_pipewire_consumer() {
    if !tools_or_skip() {
        return;
    }
    let sway = waycapture_wayland::sway_or_skip!(ONE);
    let window = sway.window("waycast.pipewire", "gray");
    let id = sway
        .capture()
        .get_all_toplevels()
        .iter()
        .find(|t| t.app_id == "waycast.pipewire")
        .expect("the window")
        .identifier
        .clone();
    let (_home, home) = testing::temp_home();
    let streaming = stream(&sway, &home, &["--toplevel", &id]);
    let caps = consume(&streaming);
    assert!(
        caps.contains(&format!("width=(int){}", window.size().0)),
        "{caps}"
    );
}
