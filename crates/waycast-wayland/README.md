# waycast-wayland

waycast's platform layer on Wayland: a continuous `ext-image-copy-capture-v1` session on
an output or a window (`Session`, from a `Source`). It reads the compositor's buffer
constraints (size, shm formats, dmabuf formats), makes the buffers frames go into (memfd
shared memory, or with the default `dmabuf` feature GPU memory on the compositor's device,
or both)
and captures frame after frame into the buffer asked for, reporting each frame's damage. A
sink gets the buffers' layouts and fds (`waycast_core::SinkBuffer`). A change of the
output's (or window's) size ends the session (`Error::SizeChanged`): a raw stream can't
change its frame size.

With `kwin`, `KWinStream` has KWin stream an output or a region itself
(`zkde_screencast_unstable_v1`) and names the PipeWire node it made, to pass on as it is:
KDE has no ext-image-copy-capture.

License: BSD-2-Clause ([LICENSE](LICENSE)), libwayshot's screencast.
