//! The GPU to read frames back on: the compositor's, the one that made the buffers.

#[cfg(feature = "dmabuf")]
use std::path::{Path, PathBuf};

#[cfg(feature = "dmabuf")]
use waycast_wayland::WayshotConnection;

#[cfg(all(test, any(feature = "egl", feature = "vulkan")))]
mod tests;

/// The render node of the GPU the compositor renders on, when it names one (not a software
/// renderer). Asks the compositor once; the connection then allocates GPU buffers there.
#[cfg(feature = "dmabuf")]
pub fn compositor_render_node(capture: &mut WayshotConnection) -> Option<PathBuf> {
    if !matches!(capture.use_compositor_dmabuf(), Ok(true)) {
        return None;
    }
    capture.dmabuf_render_node().map(Path::to_path_buf)
}

/// An EGL backend on `node`'s GPU; on the first GPU without a node, or when EGL can't tell
/// which device `node` is (no `EGL_EXT_device_drm`).
///
/// # Errors
///
/// [`EglBackend::new`](waycast_egl::EglBackend::new)'s.
#[cfg(feature = "egl")]
pub fn egl_backend(node: Option<&Path>) -> Result<waycast_egl::EglBackend, waycast_egl::Error> {
    pick(
        node,
        waycast_egl::EglBackend::for_render_node,
        waycast_egl::EglBackend::new,
    )
}

/// A Vulkan backend on `node`'s GPU; on the first GPU without a node, or when Vulkan can't
/// tell which device `node` is (no `VK_EXT_physical_device_drm`).
///
/// # Errors
///
/// [`VulkanBackend::new`](waycast_vulkan::VulkanBackend::new)'s.
#[cfg(feature = "vulkan")]
pub fn vulkan_backend(
    node: Option<&Path>,
) -> Result<waycast_vulkan::VulkanBackend, waycast_vulkan::Error> {
    pick(
        node,
        waycast_vulkan::VulkanBackend::for_render_node,
        waycast_vulkan::VulkanBackend::new,
    )
}

/// `on(node)`, else `first()`.
#[cfg(any(feature = "egl", feature = "vulkan"))]
fn pick<B, E>(
    node: Option<&Path>,
    on: impl FnOnce(&Path) -> Result<B, E>,
    first: impl FnOnce() -> Result<B, E>,
) -> Result<B, E> {
    match node.map(on) {
        Some(Ok(backend)) => Ok(backend),
        _ => first(),
    }
}
