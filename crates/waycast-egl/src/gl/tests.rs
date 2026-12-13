use super::*;

extern "system" fn nothing() {}

#[test]
fn a_missing_entry_point_is_named() {
    let err = Gl::load(|_| None).unwrap_err();
    assert!(matches!(err, Error::Missing("glGetError")), "{err:?}");
    let err = Gl::load(|name| (name != "glEGLImageTargetTexture2DOES").then_some(nothing as _))
        .unwrap_err();
    assert!(
        matches!(err, Error::Missing("glEGLImageTargetTexture2DOES")),
        "{err:?}"
    );
}

#[test]
fn every_entry_point_is_looked_up_by_its_name() {
    let mut asked = Vec::new();
    Gl::load(|name| {
        asked.push(name.to_string());
        Some(nothing as _)
    })
    .unwrap();
    assert_eq!(asked.len(), 12);
    assert!(asked.iter().all(|n| n.starts_with("gl")), "{asked:?}");
}
