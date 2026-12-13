use clap::CommandFactory;

use super::*;

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(std::iter::once("waycast").chain(args.iter().copied()))
}

#[test]
fn the_command_is_well_formed() {
    Cli::command().debug_assert();
}

#[test]
fn defaults_are_the_first_output_at_30_fps_without_the_cursor() {
    let cli = parse(&[]).unwrap();
    assert_eq!(cli.output, None);
    assert_eq!(cli.fps.get(), 30);
    assert!(!cli.cursor && !cli.print_format);
    #[cfg(feature = "pipewire")]
    assert!(!cli.pipewire);
    assert_eq!(cli.geometry, None);
}

#[test]
fn options_are_read() {
    let cli = parse(&["-o", "DP-1", "--fps", "60", "-c", "-G", "0,0 10x10"]).unwrap();
    assert_eq!(cli.output.as_deref(), Some("DP-1"));
    assert_eq!(cli.fps.get(), 60);
    assert!(cli.cursor);
    assert_eq!(cli.geometry.as_deref(), Some("0,0 10x10"));
}

#[test]
fn zero_fps_is_bad_usage() {
    assert!(parse(&["--fps", "0"]).is_err());
}

#[cfg(feature = "pipewire")]
#[test]
fn print_format_and_pipewire_conflict() {
    assert!(parse(&["--print-format", "--pipewire"]).is_err());
}

#[test]
fn a_window_is_read_and_takes_no_output_or_region() {
    let cli = parse(&["--toplevel", "abc123"]).unwrap();
    assert_eq!(cli.toplevel.as_deref(), Some("abc123"));
    assert!(parse(&["--toplevel", "abc123", "-o", "DP-1"]).is_err());
    assert!(parse(&["--toplevel", "abc123", "-G", "0,0 10x10"]).is_err());
}
