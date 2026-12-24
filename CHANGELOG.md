# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed

- waycast (`--pipewire`): a consumer that asks for another highest frame rate than `--fps`
  (isocast: its project's) links; it failed with "no more input formats". It gets at most the
  lower of the two rates.

## [0.2.1] - 2026-12-24

### Fixed

- waycast (`--pipewire`): a consumer that can't import the GPU's buffers (isocast, a plain
  `pipewiresrc`) gets shared memory; it failed with "no more input formats". The stream
  offers both kinds, GPU buffers first.

## [0.2.0] - 2026-12-14

### Changed

- Dependency requirements name only the major version (`clap = "4"`, not `"4.6"`).
- On waycapture 0.2, whose API names no consumer (`CaptureConnection`, …). Live tests run
  when `WAYCAPTURE_LIVE_TESTS=1` (was `WAYSHOT_LIVE_TESTS` or `WAYSIP_LIVE_TESTS`).

### Fixed

- waycast-app: a raw stream whose dmabuf read-back fails says why (the GPU backend's
  error), not only "reading the dmabuf back failed".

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

First release: waycast, split from wayshot's monorepo (`experimental/monorepo`, 598cf66),
over [waycapture](https://github.com/gigas002/waycapture).

### Added

- `waycast [-o OUTPUT] [--fps N] [-c] [-G GEOMETRY] [--print-format] [--pipewire]`: an
  output as raw frames on stdout at a constant rate (`--print-format` says what they are,
  in ffmpeg's terms), or with `--pipewire` as a PipeWire stream whose node id it prints,
  the compositor's dmabufs passed through.
- `kwin` feature: `--pipewire` on KDE passes on KWin's own screencast
  (`zkde_screencast_unstable_v1`); `data/waycast.desktop` grants it.
- GPU read-back of dmabufs the CPU can't read, on the compositor's GPU: `egl` (EGL and
  OpenGL ES 2) and `vulkan` (`ash` from git).
- Crates `waycast-core`, `waycast-wayland`, `waycast-pipewire`, `waycast-egl`,
  `waycast-vulkan` and `waycast-app`.
