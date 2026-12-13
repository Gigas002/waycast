# waycast-core

The domain layer of waycast: what a stream is asked for (`StreamParams`: rate, cursor,
region) and what it gives (`StreamFormat`, with the line `waycast --print-format` prints),
when frames go out (`Pacer`, a constant rate for raw frames; `RateLimit`, a cap),
the buffers frames are captured into (`BufferLayout`: shm or dmabuf), the part of one a
region keeps (`buffer_crop`, turned back onto the unrotated buffer) and its rows,
how a frame's pixel format is named by DRM (its fourcc) and by ffmpeg (`bgr0`), and the
family's ports: `FrameSink` (where frames go: `waycast-pipewire`, or raw frames in
`waycast-app`) and `GpuBackend` (reading back a dmabuf the CPU can't: `waycast-egl`). No
IO.

License: BSD-2-Clause ([LICENSE](LICENSE)), libwayshot's screencast.
