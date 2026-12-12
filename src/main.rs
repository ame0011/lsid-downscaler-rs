//! Command-line interface for the LSID downscaler.

use std::fs;
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use image::ImageFormat;
use lsid_downscaler::{Error, Options, Result, Target, downscale, geometry, io};
use num_traits::Float;

#[derive(Parser)]
#[command(
    name = "lsid-downscaler",
    about = "High-quality image downscaling with LSID (co-occurrence-guided kernel filtering)",
    version
)]
struct Cli {
    /// Input image path; `-` reads the image from standard input.
    input: PathBuf,

    /// Output image path; the format is inferred from the extension, or `-`
    /// writes the image to standard output (see `--format`).
    output: PathBuf,

    /// Downscaling factor; must be a finite number greater than 1.
    #[arg(short, long, default_value_t = 4.0)]
    scale: f64,

    /// Co-occurrence weight strength; must be a finite number. Larger values
    /// make the normalised co-occurrence dominate the weight; near 0
    /// approaches a box average. Negative values invert the weighting (rare
    /// colours are emphasised instead of common ones), so at least 1 is
    /// recommended.
    #[arg(short, long, default_value_t = 5.0)]
    alpha: f64,

    /// Neighbourhood size `K` for co-occurrence learning. The paper recommends
    /// `K >= scale`; when omitted, `K` defaults to `ceil(scale)`.
    #[arg(short, long)]
    k: Option<usize>,

    /// Floating-point precision of the pipeline. `f64` matches the reference
    /// implementation; `f32` halves the memory footprint and speeds up the
    /// filter, at the cost of rare +-1 rounding differences in the output.
    #[arg(short, long, value_enum, default_value_t = Precision::F64)]
    precision: Precision,

    /// Image format for standard-output (`-`) writes; the default is png.
    /// A file output takes its format from its extension and rejects
    /// `--format`.
    #[arg(long, value_enum)]
    format: Option<OutputFormat>,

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

/// Image formats for standard-output (`-`) writes; a pipe carries no file
/// name to infer a format from.
#[derive(ValueEnum, Clone, Copy, PartialEq, Eq)]
enum OutputFormat {
    /// Lossless PNG; can carry an ICC profile.
    Png,
    /// JPEG (lossy).
    Jpeg,
    /// Lossless WebP.
    Webp,
    /// TIFF; can carry an ICC profile.
    Tiff,
    /// BMP.
    Bmp,
}

impl OutputFormat {
    fn image_format(self) -> ImageFormat {
        match self {
            OutputFormat::Png => ImageFormat::Png,
            OutputFormat::Jpeg => ImageFormat::Jpeg,
            OutputFormat::Webp => ImageFormat::WebP,
            OutputFormat::Tiff => ImageFormat::Tiff,
            OutputFormat::Bmp => ImageFormat::Bmp,
        }
    }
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
    // Validate the numeric options before touching the input: a bad flag
    // value should fail immediately instead of after decoding a possibly
    // large image. `downscale` re-checks both for library callers.
    geometry::check_scale(cli.scale)?;
    if !cli.alpha.is_finite() {
        return Err(Error::InvalidAlpha(cli.alpha));
    }
    let to_stdout = cli.output.as_path() == Path::new("-");
    // A file output takes its format from its extension; `--format` only
    // applies to the standard-output pipe.
    if cli.format.is_some() && !to_stdout {
        return Err(Error::FormatWithFileOutput);
    }
    if !to_stdout && cli.output.exists() {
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
        target: Target::Scale(cli.scale),
        alpha: cli.alpha,
        // Default K follows the paper's recommendation `K >= scale`: when
        // omitted, `downscale` uses the window size (the ceiling of the
        // scale). An explicit `--k` is used as given.
        k: cli.k,
    };
    // The precision selects which monomorphisation of the pipeline runs;
    // there is no runtime dispatch inside the pipeline itself.
    match cli.precision {
        Precision::F64 => run_with::<f64>(cli, &options),
        Precision::F32 => run_with::<f32>(cli, &options),
    }
}

fn run_with<T: Float + Send + Sync>(cli: &Cli, options: &Options) -> Result<()> {
    let loaded = if cli.input.as_path() == Path::new("-") {
        load_stdin_image::<T>()?
    } else {
        io::load_image::<T>(&cli.input)?
    };
    let (output, timings) = downscale(&loaded.image, options)?;
    if cli.output.as_path() == Path::new("-") {
        let format = cli.format.unwrap_or(OutputFormat::Png).image_format();
        io::save_image_to_writer(
            &output,
            format,
            loaded.original_icc.as_deref(),
            std::io::stdout().lock(),
        )?;
    } else {
        io::save_image(&output, &cli.output, loaded.original_icc.as_deref())?;
    }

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

/// Read all of standard input and decode it as an image.
fn load_stdin_image<T: Float + Send + Sync>() -> Result<io::LoadedImage<T>> {
    // Reading a terminal would block forever with no way to send an image.
    if std::io::stdin().is_terminal() {
        return Err(Error::StdinIsTerminal);
    }
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Read {
            path: PathBuf::from(io::STDIN_LABEL),
            source: e,
        })?;
    io::load_image_from_bytes::<T>(&bytes)
}
