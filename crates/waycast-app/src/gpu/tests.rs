use std::cell::Cell;
use std::path::Path;

use super::pick;

#[test]
fn the_node_s_gpu_is_taken_when_it_opens() {
    let first = Cell::new(false);
    let got = pick(
        Some(Path::new("/dev/dri/renderD129")),
        |node| Ok::<_, ()>(node.to_path_buf()),
        || {
            first.set(true);
            Ok("first".into())
        },
    );
    assert_eq!(got, Ok("/dev/dri/renderD129".into()));
    assert!(!first.get(), "the first GPU isn't opened");
}

#[test]
fn the_first_gpu_is_taken_without_a_node_or_when_the_node_s_fails() {
    let first = || Ok::<_, ()>("first".to_string());
    assert_eq!(
        pick(None, |_| Ok("node".to_string()), first),
        Ok("first".into())
    );
    assert_eq!(
        pick(Some(Path::new("/dev/null")), |_| Err(()), first),
        Ok("first".into())
    );
}
