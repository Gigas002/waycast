use clap::Parser;

use super::*;

fn cli(args: &[&str]) -> Cli {
    Cli::try_parse_from(std::iter::once("waycast").chain(args.iter().copied())).unwrap()
}

#[test]
fn the_request_carries_the_options() {
    let request = request(&cli(&["-o", "DP-1", "--fps", "12", "-c", "-G", "1,2 3x4"])).unwrap();
    assert_eq!(request.output.as_deref(), Some("DP-1"));
    assert_eq!(request.params.fps.get(), 12);
    assert!(request.params.cursor);
    let region = request.params.region.unwrap().inner;
    assert_eq!((region.position.x, region.position.y), (1, 2));
    assert_eq!((region.size.width, region.size.height), (3, 4));
}

#[test]
fn a_bad_geometry_is_bad_usage_before_connecting() {
    let err = run(&cli(&["-G", "nope"]), &mut Vec::new()).unwrap_err();
    assert!(
        matches!(&err, RunError::Usage(m) if m.contains("nope")),
        "{err}"
    );
    assert_eq!(err.exit_code(), 2);
}
