//! The `xlsigner` binary: PKCS#11 to the card, localhost to the browser.

use std::path::PathBuf;
use std::sync::Arc;

use clap::Parser;
use xlsigner::{Helper, Pkcs11Card, WindowConfirm};

/// Sign a report digest on this computer. The key stays on the card.
#[derive(Debug, Parser)]
#[command(
    name = "xlsigner",
    version,
    about = "Sign a report digest on this computer"
)]
struct Cli {
    /// The PKCS#11 module (the card's library, or SoftHSM in a test).
    #[arg(long, value_name = "FILE")]
    module: PathBuf,
    /// Origins a browser page may call from, one per flag.
    #[arg(long = "origin", value_name = "URL", required = true)]
    origins: Vec<String>,
    /// Listen on this 127.0.0.1 port. 0 asks the kernel for one.
    #[arg(long, default_value_t = 9375)]
    port: u16,
    /// The card PIN, read from this file. Not accepted on the command line.
    #[arg(long, value_name = "FILE")]
    pin_file: PathBuf,
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xlsigner: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let pin = std::fs::read_to_string(&cli.pin_file)?;
    let pin = pin.trim();
    if pin.is_empty() {
        return Err("the PIN file is empty".into());
    }
    let card = Pkcs11Card::open(&cli.module, pin)?;
    let window = WindowConfirm::new();
    let helper =
        Helper::new(cli.origins, Arc::clone(&window) as _, Arc::new(card)).on_port(cli.port);
    let session = helper.session();
    let runtime = tokio::runtime::Runtime::new()?;
    let started = runtime.block_on(helper.start())?;
    eprintln!("xlsigner listening on http://{}", started.addr);
    let shown = xlsigner::run_window(session, window);
    runtime.block_on(started.stop());
    shown?;
    Ok(())
}
