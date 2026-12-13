//! The previous name of the `xlarge` binary (spec 182, ADR 0049).
//!
//! It prints the new name and runs the same command. Kept for one release.

use clap::Parser;

fn main() -> std::process::ExitCode {
    eprintln!("{}", xlharbor::RENAMED_NOTICE);
    let cli = xlharbor::cli::Cli::parse();
    match xlharbor::run(cli) {
        Ok(code) => std::process::ExitCode::from(code),
        Err(error) => {
            eprintln!("xlarge: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
