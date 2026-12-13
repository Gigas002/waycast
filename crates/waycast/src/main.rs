//! waycast: stream a Wayland output as raw frames on stdout, or as a PipeWire stream.
//!
//! Exit codes: 0 stopped by the reader closing stdout, or `--print-format` printed; 1 the
//! stream failed; 2 bad usage.

mod app;
mod cli;
mod error;

use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    match app::run(&cli, &mut std::io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(e.exit_code())
        }
    }
}
