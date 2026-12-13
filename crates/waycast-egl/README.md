# waycast-egl

waycast's GPU backend on EGL/GL (`waycast_core::GpuBackend`), used only for a frame that
needs a GPU: `EglBackend` reads back a dmabuf the CPU can't read as it is (tiled or
compressed) into tightly packed RGBA rows. The EGL display is on the GPU itself (the
`EGL_EXT_platform_device` platform, else Mesa's surfaceless one): no Wayland display.
`EglBackend::new` takes the first GPU; `EglBackend::for_render_node` the GPU behind a DRM
node (`/dev/dri/renderD128`), the one that made the buffers (`EGL_EXT_device_drm`).
The dozen OpenGL ES 2 calls the read-back makes are loaded through `eglGetProcAddress`
(the `gl` module): no GL binding crate.

Needs `libEGL` at build and run time.

License: BSD-2-Clause ([LICENSE](LICENSE)), libwayshot's EGL.
