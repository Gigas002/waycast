# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Dependency requirements name only the major version (`clap = "4"`, not `"4.6"`).

## [0.1.3] - 2026-12-14

### Fixed

- waycast-egl: dropping one `EglBackend` no longer ends the EGL display under another on the
  same GPU in the process (EGL shares one display per GPU and doesn't count
  `eglInitialize`); the other's read-backs failed with "EGL is not initialized", and
  waycast's GPU tests failed about one run in three when run in parallel.
- waycast-pipewire (`--pipewire`): the last frame goes again when the stream restarts. The
  graph pauses and restarts as a consumer links, and a frame sent just before was lost; on
  a still screen, the only one, so the consumer got no frame until the screen changed.
- waycast on KWin (`kwin`): a `-G` region on no output fails with "the region misses every
  output" and exit code 1, and one partly off the outputs is clipped to them; KWin streamed
  the first as transparent frames and padded the second.
- waycast on KWin (`kwin`): raw frames and `--print-format` fail with a hint, "on KDE, KWin
  streams only with --pipewire", after the missing protocol's name.

## [0.1.2] - 2026-12-13

### Fixed

- waycast: the binary's crate takes its description from the workspace, so Cargo no longer warns about an unused `workspace.package.description`.

## [0.1.1] - 2026-12-13

### Added

- waycast: `--toplevel IDENTIFIER` streams a window (raw frames or `--pipewire`) at its
  own size, through `ext-foreign-toplevel-image-capture-source-v1`; waycast-wayland's
  `Session::new` takes a `Source` (an output or a window).

## [0.1.0] - 2026-12-13

### Added

- waycast-egl: `EglBackend::for_render_node`, on the GPU behind a DRM node
  (EGL_EXT_device_drm), and `render_node`, the GPU a backend is on.
- waycast: `kwin` feature, `--pipewire` on KDE passes on KWin's own screencast
  (`zkde_screencast_unstable_v1`, of an output or a region): its PipeWire node id;
  waycast-wayland's `KWinStream`; `data/waycast.desktop` grants the interface.
- waycast-vulkan: `VulkanBackend`, a GPU backend on Vulkan (`ash` from git) that imports a
  dmabuf with its DRM format modifier and copies it into host memory; on the first GPU
  that can, or the one behind a render node. waycast-app and waycast have a `vulkan`
  feature (EGL first when both are on).
- waycast-app re-exports `DmabufLayout`, which `GpuBackend::read_back` takes.

- `waycast`, a new binary: `waycast [-o OUTPUT] [--fps N] [-c] [-G GEOMETRY]
  [--print-format] [--pipewire]` streams an output as raw frames on stdout at a constant
  rate (`--print-format` says what they are, in ffmpeg's terms), or with `--pipewire` as a
  PipeWire stream whose node id it prints, the compositor's dmabufs passed through.

### Changed

- waycast has its own repository, split from wayshot's monorepo branch
  (`experimental/monorepo`, 598cf66).
- waycast-egl loads its OpenGL ES calls through EGL and no longer depends on `gl`.

- New crate `waycast-core` (BSD-2-Clause): waycast's domain: the pixel formats' DRM
  fourccs and ffmpeg names, and `StreamParams` / `StreamFormat` (with the
  `--print-format` line), `Pacer` (a constant frame rate), `RateLimit` (a cap), the
  buffer layouts (`BufferLayout`), `buffer_crop` (a region on the unrotated buffer) and
  the `FrameSink` and `GpuBackend` ports.
- New crate `waycast-wayland` (BSD-2-Clause): a continuous `ext-image-copy-capture-v1`
  `Session` on an output: the compositor's buffer `Constraints`, shm (memfd) or dmabuf
  buffers to capture into, and frame after frame with its damage.
- New crate `waycast-pipewire` (BSD-2-Clause): `PipeWireSink`, the `FrameSink` on
  PipeWire. It publishes a video stream (it drives the graph) whose buffers are the capture
  session's own: dmabufs go through untouched with their DRM modifier, shm goes out as
  memfd buffers, each with a timestamp and the region's crop meta. With `testing`, a
  private PipeWire daemon and a test consumer.
- New crate `waycast-egl` (BSD-2-Clause): `EglBackend`, the `GpuBackend` on EGL and
  OpenGL ES 2. It reads back a dmabuf the CPU can't read as it is into RGBA rows, on an EGL
  display on the GPU itself (no Wayland display).
- New crate `waycast-app` (BSD-2-Clause): `stream` runs a capture session on an output
  into a sink, paced as the sink wants; `RawSink` writes raw frames at a constant rate (the
  last one repeated while nothing changes); `raw_stream_format` describes them. Features:
  `dmabuf` and `pipewire` (default), `egl`.
- waycast-wayland: `Session::capturing`, and re-exports of the connection and outputs.

- waycapture-wayland makes no images: `screenshot`, `screenshot_all`, `screenshot_outputs`
  and `screenshot_freeze` return a `Shot` (frames, region, scale) and
  `screenshot_single_output` / `screenshot_toplevel` a `waycapture_core::Frame` over
  `FrameMemory`; `waycapture_core::compose` (feature `image`) makes the image.
  `capture_frame_copies` is `capture_frames`; `FrameCopy`, `FrameData`, the `image`
  dependency and the `png`, `jpeg`, `qoi`, `webp` and `avif` features are gone (the
  default features are `capture`, `egl`, `screencast`). wayshot composes the image itself.

- Every crate moved into `crates/`.
- The crate rules moved from `docs/CRATES.md` to `crates/README.md`.
- `crates/README.md` is the crate spec for every family (`waycapture`, `wayshot`, `waypicker`,
  `waycast`, `wayfreeze`, `waysip`); `crates/EXCEPTIONS.toml` lists where the code doesn't
  follow it yet, and the `crates` gate accepts exactly those.

### Removed

- CONTRIBUTING.md, CODE_OF_CONDUCT.md and `.envrc` (direnv for a Nix flake that is gone),
  left from the old repository.
- The Makefile: build with cargo; the README shows how to install the `.desktop` files that
  `kwin` builds need.
- waycapture-wayland's screencast and EGL: the `screencast` and `egl` features
  (`WayshotScreenCast`, `create_screencast_with_*`, `capture_target_frame_eglimage*`,
  `bind_target_frame_to_gl_texture`, `EGLImageGuard`, the EGL errors) and its `gl` and
  `r-egl-wayland` dependencies. Streams are `waycast-wayland`'s, GPU read-back
  `waycast-egl`'s. Its default features are now `capture` alone (`dmabuf` is opt-in).

### Fixed

- CI failed in every build job since waycast's PipeWire stream (5858f14 and later): the
  images lacked `libpipewire` (`libpipewire-0.3.pc`) and `clang` (bindgen). Every workflow
  that builds installs both; `deploy_waycapture.yml` also `libjxl`, now the default.
- waycast's GPU read-back (`egl`, `vulkan`) opened the first GPU, not necessarily the
  compositor's: on a laptop with two, Vulkan took the AMD GPU while the compositor rendered
  on the NVIDIA one. It now opens the GPU the compositor names (the first one as before
  when that can't be matched). `VulkanBackend::render_node` names a backend's GPU.
- On a compositor without ext-image-copy-capture (KDE, GNOME), every binary said "bind
  error: the requested global was not found in the registry": it now names the protocol
  (`Cannot find required wayland protocol: ext_image_copy_capture_manager_v1`).
- waycapture-wayland: dmabuf capture and screencasts always allocated a linear GBM buffer and
  failed with `EINVAL` on GPUs that offer no linear layout (NVIDIA). Buffers are now allocated
  with the modifiers the compositor advertises, linear only when it names none. Breaking:
  `DMAFrameFormat` has a `modifiers` field and is no longer `Copy`.
- waycapture-wayland: `create_screencast_with_shm` bound a new `wl_shm` global on every call
  and never released it; it uses the connection's.

## [1.8.0] - 2026-12-08

### Fixed

- `libwayshot` now destroys `wp_viewport` and `wl_surface` proxies created during
  `screenshot_freeze` (including on mid-setup errors), destroys `zwp_linux_buffer_params_v1` in
  `create_screencast_with_dmabuf`, destroys capture frames on unsupported-format / `set_len` /
  GBM errors, and reports `FramecopyFailed` when an `ext-image-copy-capture` session stops
  before advertising formats.

### Removed

- Removed the `waymirror-egl` demo crate and the `libwayshot` `waymirror` example (along
  with its `gl_loader` / `CECILL-2.1` dependency).

## [0.10.0-libwayshot] - 2026-11-07

### libwayshot 0.10.0

#### Added

- more unit tests, plus live capture, connection and screencast tests against a real (headless sway) compositor by [@Gigas002](https://github.com/Gigas002) in [#426](https://github.com/waycrate/wayshot/pull/426) and [#427](https://github.com/waycrate/wayshot/pull/427)
- Transform of the screencast is exported now, by [@Decodetalkers](https://github.com/Decodetalkers) in [#462](https://github.com/waycrate/wayshot/pull/462), which can be of help during screen capture

## [1.7.1-wayshot] - 2026-11-08
### waymirror-egl

#### Added

- unit and CLI integration tests by [@Gigas002](https://github.com/Gigas002) in [#427](https://github.com/waycrate/wayshot/pull/427)

[1.7.0-wayshot]: https://github.com/waycrate/wayshot/compare/v1.6.0...v1.7.0-wayshot

## [1.6.0] - 2026-08-04

### libwayshot 0.9.0

#### Fixed

- screencast will continue allocate the memory, only when WayshotConnection is dead, the memory will be release in [@Decodetalkers](https://github.com/Decodetalkers) in [#390](https://github.com/waycrate/wayshot/pull/390)

#### Breaking Changed

- screencast now is another feature

## [1.5.0] - 2026-05-26

### wayshot

#### Breaking Changes

- **wayshot** and **waymirror-egl** are **GPL-3.0**; **libwayshot** stays **BSD-2-Clause** ([#311](https://github.com/waycrate/wayshot/pull/311), [@Gigas002](https://github.com/Gigas002)).
    - **Migration:** confirm licensing and redistribution obligations for anything you ship or vendor; see `LICENSE-GPL` and `LICENSE-BSD`.

## [1.4.6] - 2026-03-09

### libwayshot 0.7.3

#### Changed

- screencast / capture API cleanup ([`9722235`](https://github.com/waycrate/wayshot/commit/972223507577ef7f40d49bf035e9238f5eca7cd4), [@Decodetalkers](https://github.com/Decodetalkers)).

## [1.4.3] - 2026-01-20

### libwayshot 0.7.0

#### Added

- **Screencast EGL** path, **r-egl-wayland** integration, static EGL (no `egl::Instance`), DMabuf `AsRef` usage, and **waymirror-egl** rework ([#270](https://github.com/waycrate/wayshot/pull/270), [@Decodetalkers](https://github.com/Decodetalkers)).

## [1.4.2] - 2025-12-18

### libwayshot 0.6.0

#### Added

- DMabuf screen logic for the screencast path (refresh / GBM discovery, libwaysip bump, docs) ([#248](https://github.com/waycrate/wayshot/pull/248), [@Decodetalkers](https://github.com/Decodetalkers)).

## [1.4.1] - 2025-12-15

### libwayshot 0.5.0

#### Added

- public `screencast` module and helpers, split from the screenshot-oriented surface ([`279896a`](https://github.com/waycrate/wayshot/commit/279896a060adaa385a8c6b59a38864468c2a18d8), [@Decodetalkers](https://github.com/Decodetalkers)).
- size API on output / screencast capture ([`c4dc48e`](https://github.com/waycrate/wayshot/commit/c4dc48e2de9592de1dee3fe8f7eee36673dd73c7), [@Decodetalkers](https://github.com/Decodetalkers)).

#### Changed

- screencast capture path refined for OBS-style integration ([`d481448`](https://github.com/waycrate/wayshot/commit/d481448cece7f4ebffb1858a52d8d901bd69cf69), [@Decodetalkers](https://github.com/Decodetalkers)).

## [1.4.0] - 2025-12-13

### libwayshot 0.4.0

#### Added

- zwlr-screencopy DMabuf capture and EGL helpers (`waymirror-egl` demo) ([#122](https://github.com/waycrate/wayshot/pull/122), [#90](https://github.com/waycrate/wayshot/pull/90), [@CheerfulPianissimo](https://github.com/CheerfulPianissimo)).

