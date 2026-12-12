//! `rvemu` command-line entry point.

use std::process::ExitCode;

fn main() -> ExitCode {
    println!("rvemu {} - not implemented yet", env!("CARGO_PKG_VERSION"));
    ExitCode::SUCCESS
}
