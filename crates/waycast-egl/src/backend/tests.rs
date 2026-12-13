use std::path::Path;

use super::EglBackend;
use crate::Error;
use r_egl as egl;

#[test]
fn a_node_no_gpu_is_behind_is_named() {
    // /dev/null is a character device, but no EGL device's DRM node.
    let err = EglBackend::for_render_node(Path::new("/dev/null")).unwrap_err();
    assert_eq!(err, Error::NoDevice("/dev/null".to_string()));
    assert_eq!(err.to_string(), "no EGL device behind /dev/null");
}

#[test]
fn a_missing_node_is_named_with_why() {
    let err = EglBackend::for_render_node(Path::new("/nonexistent/renderD999")).unwrap_err();
    assert!(
        matches!(&err, Error::NoDevice(why) if why.starts_with("/nonexistent/renderD999: ")),
        "{err}"
    );
}

/// Regression: EGL gives every backend on a GPU the same display and doesn't count
/// `eglInitialize`, so dropping one backend terminated the display under another, whose
/// next read-back failed with "EGL is not initialized" (waycast's GPU tests, run in
/// parallel, failed about one run in three).
#[test]
fn dropping_a_backend_leaves_the_display_to_the_others() {
    let first = match EglBackend::new() {
        Ok(first) => first,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    let second = EglBackend::new().expect("a second backend on the same GPU");
    assert_eq!(
        first.display.as_ptr(),
        second.display.as_ptr(),
        "one display"
    );
    drop(second);
    assert!(
        egl::API
            .query_string(Some(first.display), egl::VENDOR)
            .is_ok(),
        "the first backend's display is still initialized"
    );
}
