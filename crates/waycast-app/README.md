# waycast-app

waycast's use case: `stream` runs a capture session on an output or a window into a sink
(`waycast_core::FrameSink`), paced as the sink wants. `RawSink` writes raw frames (rows
packed, the region's only) to any `Write` at a constant rate, the last frame repeated while
the screen doesn't change; with `egl` (`EglBackend`) or `vulkan` (`VulkanBackend`), a GPU
reads back frames the compositor only offers as dmabufs, on the compositor's GPU
(`compositor_render_node`, then `egl_backend` or `vulkan_backend`). With `pipewire` (default), `PipeWireSink` publishes each change as a PipeWire
stream, dmabufs passed through untouched, or shared memory for a consumer that can't import
them. `raw_stream_format` is what raw frames look like
(`waycast --print-format`).

With `kwin`, `KWinStream` and `KWinTarget` (waycast-wayland's): KWin's own PipeWire stream.

Features: `dmabuf` and `pipewire` on by default, `egl`, `vulkan` and `kwin` off.

License: BSD-2-Clause ([LICENSE](LICENSE)).
