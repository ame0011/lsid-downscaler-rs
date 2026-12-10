//! Command-line interface for the LSID downscaler.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use lsid_downscaler_rs::{downscale, io, Options, Result};

#[derive(Parser)]
#[command(
    name = "lsid-downscaler-rs",
    about = "High-quality image downscaling with LSID (co-occurrence-guided kernel filtering)",
    version
)]
struct Cli {
    /// Input image path.
    input: PathBuf,

    /// Output image path; the format is inferred from the extension.
    output: PathBuf,

    /// Downscaling factor; must be a finite number greater than 1.
    #[arg(long, default_value_t = 4.0)]
    scale: f64,

    /// Co-occurrence weight strength. Larger values make the normalised
    /// co-occurrence dominate the weight; near 0 approaches a box average.
    #[arg(long, default_value_t = 5.0)]
    alpha: f64,

    /// Neighbourhood size `K` for co-occurrence learning. The paper recommends
    /// `K >= scale`.
    #[arg(long, default_value_t = 3)]
    k: usize,

    /// Print per-stage timings to stderr.
    #[arg(long)]
    timings: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> Result<()> {
    let loaded = io::load_image::<f64>(&cli.input)?;
    let options = Options {
        scale: cli.scale,
        alpha: cli.alpha,
        k: cli.k,
    };
    let (output, timings) = downscale(&loaded.image, &options)?;
    io::save_image(&output, &cli.output, loaded.original_icc.as_deref())?;

    if cli.timings {
        eprintln!(
            "guide {:.3}s | co-occurrence {:.3}s | filter {:.3}s | total {:.3}s",
            timings.guide.as_secs_f64(),
            timings.cooccurrence.as_secs_f64(),
            timings.filter.as_secs_f64(),
            timings.total().as_secs_f64(),
        );
    }
    Ok(())
}