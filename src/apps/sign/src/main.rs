//! The walk binary: the community server, plus the screen where a person
//! signs a report. The community binary does not build this.

use std::process::ExitCode;

fn main() -> ExitCode {
    if let Err(err) = xlarge_sign::boot() {
        eprintln!("{err}");
        return ExitCode::FAILURE;
    }
    xlarge::serve_with(xlarge_sign::modules())
}
