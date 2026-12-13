use std::path::Path;

use super::EglBackend;
use crate::Error;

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
