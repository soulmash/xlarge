//! The apiary's server: the community server with this vertical added
//! (spec 207 step 2.3). The kinds and the ports first, then `serve_with`,
//! which installs the modules before anything reads the module list.

fn main() -> std::process::ExitCode {
    outside_vertical::prepare();
    xlarge::serve_with(outside_vertical::EXTRAS)
}
