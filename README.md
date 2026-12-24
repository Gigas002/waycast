# waycast

Screencast for Wayland compositors: raw frames or a PipeWire stream.

It builds on [waycapture](https://github.com/gigas002/waycapture), a git dependency
on its `master` branch.

Streams an output or a window of a Wayland desktop: raw frames on stdout, or a PipeWire
stream.

`waycast [-o OUTPUT | --toplevel IDENTIFIER] [--fps N] [-c] [-G GEOMETRY] [--print-format] [--pipewire]`

- Raw frames (the default): the compositor's pixels as they are, rows packed, and nothing
  else on stdout, at exactly `--fps` frames a second (30 by default): the last frame
  repeats while the screen doesn't change, so a reader that counts frames keeps time.
  `--print-format` prints what they are, `WIDTHxHEIGHT PIX_FMT FPS` with ffmpeg's pixel
  format name, and exits. Closing stdout stops waycast.

  ```sh
  read size fmt fps < <(waycast --print-format)
  waycast | ffmpeg -f rawvideo -video_size "$size" -pix_fmt "$fmt" -framerate "$fps" -i - out.mkv
  ```

- `--pipewire`: publishes a PipeWire video stream, prints its node id on stdout and streams
  each change (at most `--fps` a second, or the consumer's rate when lower) until
  stopped. The compositor's GPU buffers (dmabufs) pass through untouched when it names
  its GPU; a consumer that can't import them gets shared memory, as memfd buffers. Never
  converted.

`--toplevel IDENTIFIER` streams a window at its own size instead of an output, by the
identifier the compositor gives it (`wayshot --list-toplevels` lists them); it takes no
`-o` or `-G`, and a resize ends the stream like an output's does. The compositor must
support `ext-foreign-toplevel-image-capture-source-v1` as well.

`-G "X,Y WxH"` (a slurp geometry, as `waysip` prints) keeps a region: raw frames are its
rows; PipeWire frames are whole, with a crop. Frames are never turned: on a rotated output
they come as the output's buffer lies. A change of the output's size ends the stream with
an error. The compositor must support `ext-image-copy-capture-v1`.

Features: `pipewire` (default); `egl` or `vulkan` reads back frames the compositor offers
only as GPU buffers (EGL when both are on), on the GPU the compositor names (else the
first); `kwin` (with `pipewire`) streams KDE, which has
no ext-image-copy-capture: `--pipewire` has KWin make the stream (`zkde_screencast`) of the
output or the `-G` region and prints KWin's node id, until stopped or KWin closes it (KWin
paces it: `--fps` is unused; raw frames and `--print-format` need ext-image-copy-capture).
KWin may offer its screencast only to programs whose `.desktop` file grants it: install
`data/waycast.desktop` to `/usr/share/applications`.

Exit codes: 0 when the reader closed stdout or `--print-format` printed; 1 when the stream
failed; 2 bad usage.

License: BSD-2-Clause ([LICENSE](crates/waycast/LICENSE)).

## Crates

- [`waycast-core`](crates/waycast-core/README.md)
- [`waycast-wayland`](crates/waycast-wayland/README.md)
- [`waycast-pipewire`](crates/waycast-pipewire/README.md)
- [`waycast-egl`](crates/waycast-egl/README.md)
- [`waycast-vulkan`](crates/waycast-vulkan/README.md)
- [`waycast-app`](crates/waycast-app/README.md)
- [`waycast`](crates/waycast/README.md)

What each owns and may depend on: [crates/README.md](crates/README.md).

## Related repositories

- [waycapture](https://github.com/gigas002/waycapture): Screen capture for Wayland compositors: geometry, ext-image-copy-capture, KWin.
- [wayshot](https://github.com/gigas002/wayshot/tree/experimental/ng): Screenshot tool for Wayland compositors implementing ext-image-copy-capture-v1.
- [waypicker](https://github.com/gigas002/waypicker): Color picker for Wayland compositors implementing ext-image-copy-capture-v1.
- [wayfreeze](https://github.com/gigas002/wayfreeze): Freezes the screen of a Wayland compositor while a command runs.
- [waysip](https://github.com/gigas002/waysip/tree/experimental/ng): Area selector for Wayland compositors, like slurp.
