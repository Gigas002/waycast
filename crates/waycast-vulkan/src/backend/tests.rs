use super::*;

#[test]
fn a_device_node_s_number_is_its_major_and_minor() {
    // Linux's memory devices: /dev/null is 1:3.
    assert_eq!(device_number(Path::new("/dev/null")), Ok((1, 3)));
}

#[test]
fn a_missing_render_node_names_itself() {
    let err = device_number(Path::new("/dev/dri/renderD999")).unwrap_err();
    assert!(
        matches!(&err, Error::NoDevice(at) if at.contains("/dev/dri/renderD999")),
        "{err}"
    );
}
