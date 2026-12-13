//! The EGL display and GL context on the GPU, and the read-back of a dmabuf through them.

use std::ffi::{CStr, c_char, c_void};
use std::os::fd::BorrowedFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use r_egl as egl;
use waycast_core::{DmabufLayout, GpuBackend, Position, Region};

use crate::gl::{self, Gl};
use crate::{Error, attribs};

#[cfg(test)]
mod tests;

/// `EGL_EXT_platform_device`: a display on an EGL device (a GPU), no window system.
const PLATFORM_DEVICE_EXT: egl::Enum = 0x313F;
/// `EGL_MESA_platform_surfaceless`: a display on Mesa's default GPU, no window system.
const PLATFORM_SURFACELESS_MESA: egl::Enum = 0x31DD;

/// `EGL_EXT_device_drm`: the device's primary DRM node.
const DRM_DEVICE_FILE_EXT: egl::Int = 0x3233;
/// `EGL_EXT_device_drm_render_node`: the device's DRM render node.
const DRM_RENDER_NODE_FILE_EXT: egl::Int = 0x3377;

type QueryDevices = unsafe extern "system" fn(egl::Int, *mut *mut c_void, *mut egl::Int) -> u32;
type QueryDeviceString = unsafe extern "system" fn(*mut c_void, egl::Int) -> *const c_char;

/// The displays this process initialized, with how many backends use each. EGL gives every
/// backend on a GPU the same display and doesn't count `eglInitialize`: one backend's
/// `eglTerminate` would end the display under the others ("EGL is not initialized").
static USERS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

/// Initializes `display` for one more backend.
fn acquire(display: egl::Display) -> Result<(), Error> {
    let mut users = USERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let key = display.as_ptr() as usize;
    egl::API
        .initialize(display)
        .map_err(egl_error("eglInitialize"))?;
    match users.iter_mut().find(|(d, _)| *d == key) {
        Some((_, count)) => *count += 1,
        None => users.push((key, 1)),
    }
    Ok(())
}

/// Lets go of `display` for one backend; the last one terminates it.
fn release(display: egl::Display) {
    let mut users = USERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let key = display.as_ptr() as usize;
    if let Some(at) = users.iter().position(|(d, _)| *d == key) {
        users[at].1 -= 1;
        if users[at].1 == 0 {
            users.swap_remove(at);
            let _ = egl::API.terminate(display);
        }
    }
}

fn egl_error(call: &'static str) -> impl Fn(egl::Error) -> Error {
    move |e| Error::Egl {
        call,
        error: e.to_string(),
    }
}

fn gl_check(gl: &Gl, call: &'static str) -> Result<(), Error> {
    #[allow(unsafe_code)]
    // SAFETY: the backend's context is current on this thread.
    let code = unsafe { (gl.get_error)() };
    if code == gl::NO_ERROR {
        Ok(())
    } else {
        Err(Error::Gl { call, code })
    }
}

/// Reads back dmabufs on the GPU through EGL and OpenGL ES 2. Its GL context is current on
/// the thread that made it, so it stays on that thread.
#[derive(Debug)]
pub struct EglBackend {
    display: egl::Display,
    context: egl::Context,
    gl: Gl,
    render_node: Option<PathBuf>,
}

impl EglBackend {
    /// Opens an EGL display on the first GPU (`EGL_EXT_platform_device`, else Mesa's
    /// surfaceless platform) with an OpenGL ES 2 context current on this thread.
    ///
    /// # Errors
    ///
    /// [`Error::NoDisplay`] without a GPU EGL display; [`Error::Missing`] when EGL lacks
    /// dmabuf import or a surfaceless context; [`Error::Egl`] when a call fails.
    pub fn new() -> Result<Self, Error> {
        Self::on(open_display(None)?)
    }

    /// As [`EglBackend::new`], on the GPU behind `node` (a DRM render or primary node,
    /// `/dev/dri/renderD128`): the one that made the buffers. Needs `EGL_EXT_device_drm`.
    ///
    /// # Errors
    ///
    /// [`Error::NoDevice`] when no EGL device is that GPU (or `node` isn't a device); as
    /// [`EglBackend::new`] after.
    pub fn for_render_node(node: &Path) -> Result<Self, Error> {
        let device = std::fs::metadata(node)
            .map_err(|e| Error::NoDevice(format!("{}: {e}", node.display())))?
            .rdev();
        let opened = open_display(Some(device)).map_err(|e| match e {
            Error::NoDevice(_) => Error::NoDevice(node.display().to_string()),
            e => e,
        })?;
        Self::on(opened)
    }

    /// The render node of the GPU this backend is on, when EGL names it.
    pub fn render_node(&self) -> Option<&Path> {
        self.render_node.as_deref()
    }

    fn on((display, render_node): (egl::Display, Option<PathBuf>)) -> Result<Self, Error> {
        acquire(display)?;
        // Every failure lets the display go again: it may be the last user.
        Self::set_up(display).map_or_else(
            |e| {
                release(display);
                Err(e)
            },
            |(context, gl)| {
                Ok(Self {
                    display,
                    context,
                    gl,
                    render_node,
                })
            },
        )
    }

    /// The GL context on the initialized `display`, current on this thread.
    fn set_up(display: egl::Display) -> Result<(egl::Context, Gl), Error> {
        let api = &egl::API;
        let extensions = api
            .query_string(Some(display), egl::EXTENSIONS)
            .map_err(egl_error("eglQueryString"))?
            .to_string_lossy()
            .into_owned();
        for needed in [
            "EGL_EXT_image_dma_buf_import_modifiers",
            "EGL_KHR_surfaceless_context",
            "EGL_KHR_no_config_context",
        ] {
            if !extensions.split(' ').any(|e| e == needed) {
                return Err(Error::Missing(needed));
            }
        }
        api.bind_api(egl::OPENGL_ES_API)
            .map_err(egl_error("eglBindAPI"))?;
        #[allow(unsafe_code)]
        // SAFETY: `EGL_NO_CONFIG_KHR` is a null config, valid with EGL_KHR_no_config_context.
        let no_config = unsafe { egl::Config::from_ptr(std::ptr::null_mut()) };
        let context = api
            .create_context(
                display,
                no_config,
                None,
                &[egl::CONTEXT_CLIENT_VERSION, 2, egl::NONE],
            )
            .map_err(egl_error("eglCreateContext"))?;
        let current = api
            .make_current(display, None, None, Some(context))
            .map_err(egl_error("eglMakeCurrent"));
        match current.and_then(|()| Gl::load(|name| api.get_proc_address(name))) {
            Ok(gl) => Ok((context, gl)),
            Err(e) => {
                let _ = api.make_current(display, None, None, None);
                let _ = api.destroy_context(display, context);
                Err(e)
            }
        }
    }
}

/// The DRM files EGL names for `device`: its render node first, then its primary node.
fn device_files(device: *mut c_void) -> Vec<PathBuf> {
    let Some(query) = egl::API.get_proc_address("eglQueryDeviceStringEXT") else {
        return Vec::new();
    };
    #[allow(unsafe_code)]
    // SAFETY: `eglQueryDeviceStringEXT` (EGL_EXT_device_query) has the C signature
    // `const char *(EGLDeviceEXT device, EGLint name)`.
    let query = unsafe { std::mem::transmute::<extern "system" fn(), QueryDeviceString>(query) };
    [DRM_RENDER_NODE_FILE_EXT, DRM_DEVICE_FILE_EXT]
        .into_iter()
        .filter_map(|name| {
            #[allow(unsafe_code)]
            // SAFETY: the device came from `eglQueryDevicesEXT`; an unknown name gives null.
            let file = unsafe { query(device, name) };
            #[allow(unsafe_code)]
            // SAFETY: a non-null result is a NUL-terminated string EGL keeps alive.
            (!file.is_null()).then(|| {
                PathBuf::from(
                    unsafe { CStr::from_ptr(file) }
                        .to_string_lossy()
                        .into_owned(),
                )
            })
        })
        .collect()
}

/// Whether one of `files` is the device numbered `device`.
fn is_device(files: &[PathBuf], device: u64) -> bool {
    files
        .iter()
        .any(|file| std::fs::metadata(file).is_ok_and(|m| m.rdev() == device))
}

/// A display and the render node of its GPU (when EGL names it). Without `want`, the first
/// GPU's display (the device platform, else the surfaceless one); with it, the display of
/// the EGL device whose DRM node is that device number, if any (`None` for the node).
fn open_display(want: Option<u64>) -> Result<(egl::Display, Option<PathBuf>), Error> {
    let api = &egl::API;
    if let Some(query) = api.get_proc_address("eglQueryDevicesEXT") {
        #[allow(unsafe_code)]
        // SAFETY: `eglQueryDevicesEXT` (EGL_EXT_device_enumeration) has the C signature
        // `EGLBoolean (EGLint max, EGLDeviceEXT *devices, EGLint *count)`.
        let query = unsafe { std::mem::transmute::<extern "system" fn(), QueryDevices>(query) };
        let mut devices = [std::ptr::null_mut(); 16];
        let mut count = 0;
        #[allow(unsafe_code)]
        // SAFETY: `devices` has room for the 16 devices asked for; `count` is written.
        let ok = unsafe { query(devices.len() as egl::Int, devices.as_mut_ptr(), &mut count) };
        let found = if ok == 0 {
            0
        } else {
            usize::try_from(count).unwrap_or(0)
        };
        let candidates = match want {
            None => &devices[..found.min(1)],
            Some(_) => &devices[..found.min(devices.len())],
        };
        for &device in candidates {
            let files = device_files(device);
            if want.is_some_and(|want| !is_device(&files, want)) {
                continue;
            }
            #[allow(unsafe_code)]
            // SAFETY: the device came from `eglQueryDevicesEXT`; the list ends in `NONE`.
            let display = unsafe {
                api.get_platform_display(PLATFORM_DEVICE_EXT, device, &[egl::ATTRIB_NONE])
            };
            if let Ok(display) = display {
                return Ok((display, files.into_iter().next()));
            }
        }
    }
    if want.is_some() {
        // Not Mesa's default GPU: it may be another than the one asked for.
        return Err(Error::NoDevice(String::new()));
    }
    #[allow(unsafe_code)]
    // SAFETY: the surfaceless platform takes `EGL_DEFAULT_DISPLAY` (null); the list ends in
    // `NONE`.
    unsafe {
        api.get_platform_display(
            PLATFORM_SURFACELESS_MESA,
            std::ptr::null_mut(),
            &[egl::ATTRIB_NONE],
        )
    }
    .map(|display| (display, None))
    .map_err(|e| Error::NoDisplay(e.to_string()))
}

impl Drop for EglBackend {
    fn drop(&mut self) {
        let api = &egl::API;
        let _ = api.make_current(self.display, None, None, None);
        let _ = api.destroy_context(self.display, self.context);
        release(self.display);
    }
}

/// GL objects deleted on drop.
struct GlObjects {
    gl: Gl,
    texture: u32,
    framebuffer: u32,
}

impl Drop for GlObjects {
    fn drop(&mut self) {
        #[allow(unsafe_code)]
        // SAFETY: the names came from this context's `glGen*`; deleting 0 is a no-op.
        unsafe {
            (self.gl.delete_framebuffers)(1, &self.framebuffer);
            (self.gl.delete_textures)(1, &self.texture);
        }
    }
}

/// An `EGLImage` destroyed on drop.
struct Image {
    display: egl::Display,
    image: egl::Image,
}

impl Drop for Image {
    fn drop(&mut self) {
        let _ = egl::API.destroy_image(self.display, self.image);
    }
}

impl GpuBackend for EglBackend {
    type Error = Error;

    fn read_back(
        &mut self,
        layout: &DmabufLayout,
        fds: &[BorrowedFd<'_>],
        crop: Option<Region>,
        out: &mut Vec<u8>,
    ) -> Result<(), Error> {
        let crop = crop.unwrap_or(Region {
            position: Position::default(),
            size: layout.size,
        });
        let fits = crop.position.x >= 0
            && crop.position.y >= 0
            && crop.position.x as u32 + crop.size.width <= layout.size.width
            && crop.position.y as u32 + crop.size.height <= layout.size.height;
        if !fits {
            return Err(Error::Crop {
                width: layout.size.width,
                height: layout.size.height,
            });
        }
        let attribs = attribs::dmabuf(layout, fds)?;
        #[allow(unsafe_code)]
        // SAFETY: the display is initialized, the list ends in `ATTRIB_NONE` and the fds
        // outlive the call; dmabuf import takes no context and no client buffer.
        let image = unsafe {
            egl::API.create_image(
                self.display,
                egl::Context::from_ptr(egl::NO_CONTEXT),
                egl::LINUX_DMA_BUF_EXT as u32,
                egl::ClientBuffer::from_ptr(std::ptr::null_mut()),
                &attribs,
            )
        }
        .map_err(egl_error("eglCreateImage"))?;
        let image = Image {
            display: self.display,
            image,
        };
        let gl = self.gl;
        let mut objects = GlObjects {
            gl,
            texture: 0,
            framebuffer: 0,
        };
        let (width, height) = (crop.size.width as usize, crop.size.height as usize);
        out.clear();
        out.resize(width * height * 4, 0);
        #[allow(unsafe_code)]
        // SAFETY: the context is current on this thread (`EglBackend` stays on it); the
        // texture is bound before the image is attached to it; `out` holds `width * height`
        // RGBA pixels, packed (alignment 1).
        unsafe {
            (gl.gen_textures)(1, &mut objects.texture);
            (gl.bind_texture)(gl::TEXTURE_2D, objects.texture);
            (gl.image_target_texture_2d)(gl::TEXTURE_2D, image.image.as_ptr());
            gl_check(&gl, "glEGLImageTargetTexture2DOES")?;
            (gl.gen_framebuffers)(1, &mut objects.framebuffer);
            (gl.bind_framebuffer)(gl::FRAMEBUFFER, objects.framebuffer);
            (gl.framebuffer_texture_2d)(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                objects.texture,
                0,
            );
            let status = (gl.check_framebuffer_status)(gl::FRAMEBUFFER);
            if status != gl::FRAMEBUFFER_COMPLETE {
                return Err(Error::Gl {
                    call: "glCheckFramebufferStatus",
                    code: status,
                });
            }
            (gl.pixel_store_i)(gl::PACK_ALIGNMENT, 1);
            // A texture's row 0 is the buffer's first row: no flip.
            (gl.read_pixels)(
                crop.position.x,
                crop.position.y,
                width as i32,
                height as i32,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                out.as_mut_ptr().cast(),
            );
            gl_check(&gl, "glReadPixels")?;
            (gl.bind_framebuffer)(gl::FRAMEBUFFER, 0);
        }
        drop(objects);
        drop(image);
        Ok(())
    }
}
