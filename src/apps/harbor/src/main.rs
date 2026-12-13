//! The `xlarge` binary: one call into the library (spec 147).

use clap::Parser;

fn main() -> std::process::ExitCode {
    let cli = xlharbor::cli::Cli::parse();
    match xlharbor::run(cli) {
        Ok(code) => std::process::ExitCode::from(code),
        Err(error) => {
            eprintln!("xlarge: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
