//! The OpenGL ES 2 entry points the read-back uses, loaded through EGL
//! (`eglGetProcAddress`), and the constants they take: no GL binding crate for a dozen calls.

use std::ffi::c_void;

use crate::Error;

#[cfg(test)]
mod tests;

pub(crate) const NO_ERROR: u32 = 0;
pub(crate) const TEXTURE_2D: u32 = 0x0DE1;
pub(crate) const FRAMEBUFFER: u32 = 0x8D40;
pub(crate) const COLOR_ATTACHMENT0: u32 = 0x8CE0;
pub(crate) const FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
pub(crate) const PACK_ALIGNMENT: u32 = 0x0D05;
pub(crate) const RGBA: u32 = 0x1908;
pub(crate) const UNSIGNED_BYTE: u32 = 0x1401;

/// Declares [`Gl`], a table of entry points, each with its C name and signature, and its
/// loader.
macro_rules! entry_points {
    ($($field:ident = $name:literal: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        /// The GL entry points, for the context current when they were loaded.
        #[derive(Clone, Copy)]
        pub(crate) struct Gl {
            $(pub(crate) $field: unsafe extern "system" fn($($arg),*) $(-> $ret)?,)*
        }

        impl std::fmt::Debug for Gl {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct("Gl").finish_non_exhaustive()
            }
        }

        impl Gl {
            /// Every entry point from `lookup` (by C name).
            ///
            /// # Errors
            ///
            /// [`Error::Missing`] naming the first one `lookup` doesn't have.
            pub(crate) fn load(
                mut lookup: impl FnMut(&str) -> Option<extern "system" fn()>,
            ) -> Result<Self, Error> {
                Ok(Self {
                    $($field: {
                        let f = lookup($name).ok_or(Error::Missing($name))?;
                        #[allow(unsafe_code)]
                        // SAFETY: `lookup` gives the GL entry point named `$name`, whose C
                        // signature is the one declared with it here.
                        unsafe {
                            std::mem::transmute::<
                                extern "system" fn(),
                                unsafe extern "system" fn($($arg),*) $(-> $ret)?,
                            >(f)
                        }
                    },)*
                })
            }
        }
    };
}

entry_points! {
    get_error = "glGetError": fn() -> u32;
    gen_textures = "glGenTextures": fn(i32, *mut u32);
    delete_textures = "glDeleteTextures": fn(i32, *const u32);
    bind_texture = "glBindTexture": fn(u32, u32);
    image_target_texture_2d = "glEGLImageTargetTexture2DOES": fn(u32, *const c_void);
    gen_framebuffers = "glGenFramebuffers": fn(i32, *mut u32);
    delete_framebuffers = "glDeleteFramebuffers": fn(i32, *const u32);
    bind_framebuffer = "glBindFramebuffer": fn(u32, u32);
    framebuffer_texture_2d = "glFramebufferTexture2D": fn(u32, u32, u32, u32, i32);
    check_framebuffer_status = "glCheckFramebufferStatus": fn(u32) -> u32;
    pixel_store_i = "glPixelStorei": fn(u32, i32);
    read_pixels = "glReadPixels": fn(i32, i32, i32, i32, u32, u32, *mut c_void);
}
