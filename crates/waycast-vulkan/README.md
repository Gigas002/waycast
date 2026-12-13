# waycast-vulkan

waycast's GPU backend on Vulkan (`waycast_core::GpuBackend`), for the same frames as
`waycast-egl`: `VulkanBackend` imports a dmabuf the CPU can't read as it is (tiled or
compressed) as an image with its DRM format modifier, copies it into host memory and
packs it into RGBA rows. `VulkanBackend::new` takes the first GPU with dmabuf import;
`VulkanBackend::for_render_node` the GPU behind a render node (`/dev/dri/renderD128`), the
one that made the buffers.

Needs the Vulkan loader (`libvulkan.so.1`) at run time, loaded when a backend is made, and
a driver with `VK_EXT_external_memory_dma_buf`, `VK_EXT_image_drm_format_modifier` and
`VK_EXT_queue_family_foreign` (Vulkan 1.2). Formats: 8-bit RGB with or without alpha
(`XRGB8888`, `ARGB8888`, `XBGR8888`, `ABGR8888`), one plane.

Built on `ash` from git (https://github.com/ash-rs/ash, master) until a release with
Vulkan 1.4: this crate can't be published to crates.io until then.

| Module | What |
| ------ | ---- |
| `backend` | `VulkanBackend`: the instance, device and queue; a dmabuf imported, copied to host memory and packed |
| `format` | DRM fourcc to Vulkan format, and the rows to RGBA |
| `error` | `Error` |

License: BSD-2-Clause ([LICENSE](LICENSE)).
