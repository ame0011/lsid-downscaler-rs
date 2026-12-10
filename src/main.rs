//! Command-line interface for the LSID downscaler.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use lsid_downscaler_rs::{Error, Options, Result, downscale, io};
use num_traits::Float;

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
    /// Negative values invert the weighting (rare colours are emphasised
    /// instead of common ones), so at least 1 is recommended.
    #[arg(long, default_value_t = 5.0)]
    alpha: f64,

    /// Neighbourhood size `K` for co-occurrence learning. The paper recommends
    /// `K >= scale`; when omitted, `K` defaults to `ceil(scale)`.
    #[arg(long)]
    k: Option<usize>,

    /// Floating-point precision of the pipeline. `f64` matches the reference
    /// implementation; `f32` halves the memory footprint and speeds up the
    /// filter, at the cost of rare +-1 rounding differences in the output.
    #[arg(long, value_enum, default_value_t = Precision::F64)]
    precision: Precision,

    /// Print per-stage timings to stderr.
    #[arg(long)]
    timings: bool,
}

#[derive(ValueEnum, Clone, Copy, PartialEq, Eq)]
enum Precision {
    /// Single precision: less memory, faster filter.
    F32,
    /// Double precision: matches the reference implementation.
    F64,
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
    if cli.output.exists() {
        // Refuse to destroy the source image when input and output resolve to
        // the same file. Canonicalising covers case differences (Windows),
        // `./` prefixes, and symlinks; if the input cannot be canonicalised
        // (e.g. it does not exist), skip the check and let `load_image`
        // report the usual read error.
        let same_file = fs::canonicalize(&cli.input)
            .ok()
            .zip(fs::canonicalize(&cli.output).ok())
            .is_some_and(|(input, output)| input == output);
        if same_file {
            return Err(Error::InputEqualsOutput {
                path: cli.output.clone(),
            });
        }
        // Warn before the (potentially long) downscale runs, so the user
        // learns about the imminent overwrite without waiting for the pipeline.
        eprintln!("warning: the output file already exists; it will be overwritten");
    }
    let options = Options {
        scale: cli.scale,
        alpha: cli.alpha,
        // Default K follows the paper's recommendation `K >= scale`; an
        // explicit `--k` is used as given.
        k: cli.k.unwrap_or(cli.scale.ceil() as usize),
    };
    // The precision selects which monomorphisation of the pipeline runs;
    // there is no runtime dispatch inside the pipeline itself.
    match cli.precision {
        Precision::F64 => run_with::<f64>(cli, &options),
        Precision::F32 => run_with::<f32>(cli, &options),
    }
}

fn run_with<T: Float + Send + Sync>(cli: &Cli, options: &Options) -> Result<()> {
    let loaded = io::load_image::<T>(&cli.input)?;
    let (output, timings) = downscale(&loaded.image, options)?;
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
