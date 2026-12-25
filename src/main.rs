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
    /// Mutually exclusive with `--size`; when neither is given it defaults to 4.
    #[arg(short = 'r', long, help_heading = "Image quality options")]
    scale: Option<f64>,

    /// Downscale to an exact output size in pixels, e.g. `--size 1920x1080`
    /// (or the short form `-s 1920x1080`).
    /// Each axis is scaled by its own factor, so a differing aspect ratio
    /// stretches the image; both dimensions must be smaller than the input's.
    /// Omitting one dimension (`1920x` or `x1080`) keeps the aspect ratio
    /// instead: the given axis is hit exactly and the other is derived
    /// proportionally.
    /// Mutually exclusive with `--scale`.
    #[arg(
        short = 's',
        long,
        value_parser = parse_size,
        conflicts_with = "scale",
        help_heading = "Image quality options"
    )]
    size: Option<SizeSpec>,

    /// Co-occurrence weight strength; must be a finite number. Larger values
    /// make the normalised co-occurrence dominate the weight; near 0
    /// approaches a box average. Negative values invert the weighting (rare
    /// colours are emphasised instead of common ones), so at least 1 is
    /// recommended.
    #[arg(
        short,
        long,
        default_value_t = 5.0,
        help_heading = "Image quality options"
    )]
    alpha: f64,

    /// Neighbourhood size `K` for co-occurrence learning. The paper recommends
    /// `K >= scale`; when omitted, `K` defaults to the window size (the
    /// ceiling of the downscaling factor).
    #[arg(short, long, help_heading = "Image quality options")]
    k: Option<usize>,

    /// Floating-point precision of the pipeline. `f64` matches the reference
    /// implementation; `f32` halves the memory footprint and speeds up the
    /// filter, at the cost of rare +-1 rounding differences in the output.
    #[arg(
        short,
        long,
        value_enum,
        default_value_t = Precision::F64,
        help_heading = "Image quality options"
    )]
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

/// Downscaling factor used when neither `--scale` nor `--size` is given.
const DEFAULT_SCALE: f64 = 4.0;

/// What a `--size` value specified: both axes, or one axis whose counterpart
/// is derived from the input's aspect ratio.
#[derive(Clone)]
enum SizeSpec {
    /// `WIDTHxHEIGHT`: both axes given exactly.
    Full(u32, u32),
    /// `WIDTHx`: the width is given, the height is derived.
    WidthOnly(u32),
    /// `xHEIGHT`: the height is given, the width is derived.
    HeightOnly(u32),
}

/// Parses a `--size` value: `WIDTHxHEIGHT` (e.g. `1920x1080`), or a single
/// axis with the other omitted (`1280x` / `x720`) to derive it from the
/// input's aspect ratio. The `x`/`X` separator is required; a given
/// dimension must be a positive integer.
fn parse_size(s: &str) -> std::result::Result<SizeSpec, String> {
    let mut parts = s.split(['x', 'X']);
    let (Some(width), Some(height), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err("expected WIDTHxHEIGHT, e.g. 1920x1080, or one axis: 1280x / x720".to_string());
    };
    // An omitted axis is derived proportionally inside `downscale`, which
    // needs the decoded image's dimensions; at least one must be given.
    let width = if width.is_empty() {
        None
    } else {
        Some(parse_dimension(width, "width")?)
    };
    let height = if height.is_empty() {
        None
    } else {
        Some(parse_dimension(height, "height")?)
    };
    match (width, height) {
        (Some(width), Some(height)) => Ok(SizeSpec::Full(width, height)),
        (Some(width), None) => Ok(SizeSpec::WidthOnly(width)),
        (None, Some(height)) => Ok(SizeSpec::HeightOnly(height)),
        // `x` alone: the separator is there but neither axis is.
        (None, None) => Err("expected at least one dimension, e.g. 1280x or x720".to_string()),
    }
}

/// Parses one dimension of `--size`: a positive decimal integer.
fn parse_dimension(s: &str, what: &str) -> std::result::Result<u32, String> {
    match s.parse::<u32>() {
        Ok(0) => Err(format!("{what} must be at least 1, got 0")),
        Ok(n) => Ok(n),
        Err(_) => Err(format!("invalid {what} '{s}': expected a positive integer")),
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
    // Resolve the downscale target and validate the numeric options before
    // touching the input: a bad flag value should fail immediately instead of
    // after decoding a possibly large image. Comparing a target size with the
    // input needs the decoded dimensions and happens in `downscale`, which
    // re-checks everything for library callers.
    let target = match cli.size {
        Some(SizeSpec::Full(width, height)) => Target::Size {
            width: width as usize,
            height: height as usize,
        },
        // A partial size resolves inside `downscale`, which needs the
        // decoded image's aspect ratio to derive the missing axis.
        Some(SizeSpec::WidthOnly(width)) => Target::Width(width as usize),
        Some(SizeSpec::HeightOnly(height)) => Target::Height(height as usize),
        // `--size` and `--scale` are mutually exclusive (clap enforces it),
        // so at most one of the two is present here.
        None => Target::Scale(cli.scale.unwrap_or(DEFAULT_SCALE)),
    };
    if let Target::Scale(scale) = target {
        geometry::check_scale(scale)?;
    }
    if !cli.alpha.is_finite() {
        return Err(Error::InvalidAlpha(cli.alpha));
    }
    let to_stdout = cli.output.as_path() == Path::new("-");
    // A file output takes its format from its extension; `--format` only
    // applies to the standard-output pipe.
    if cli.format.is_some() && !to_stdout {
        return Err(Error::FormatWithFileOutput);
    }
    if !to_stdout {
        // Fail before decoding the (possibly large) input when the output
        // directory is missing instead of letting `save_image` discover it
        // after the whole downscale has run. A bare file name has an empty
        // parent (the current directory), which always exists.
        if let Some(parent) = cli.output.parent()
            && !parent.as_os_str().is_empty()
            && !parent.is_dir()
        {
            return Err(Error::OutputDirectoryMissing {
                path: parent.to_path_buf(),
            });
        }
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
        target,
        alpha: cli.alpha,
        // Default K follows the paper's recommendation `K >= scale`: when
        // omitted, `downscale` uses the window size (the ceiling of the
        // downscaling factor). An explicit `--k` is used as given.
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
