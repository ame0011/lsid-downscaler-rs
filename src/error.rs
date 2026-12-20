//! Error types for the LSID downscaler.

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    /// `--scale` was not a finite number greater than 1.
    #[error("scale must be a finite number greater than 1, got {0}")]
    InvalidScale(f64),

    /// `--alpha` was not a finite number.
    #[error("alpha must be a finite number, got {0}")]
    InvalidAlpha(f64),

    /// The requested output size is not a valid downscale target: both
    /// dimensions must be at least 1 and strictly smaller than the input's.
    #[error(
        "target size {target_width}x{target_height} must be at least 1x1 and smaller than the input ({width}x{height})"
    )]
    InvalidTargetSize {
        width: u32,
        height: u32,
        target_width: u32,
        target_height: u32,
    },

    /// The image is too small for the requested window size.
    #[error("image ({width}x{height}) is too small for scale {scale}x ({window}x{window} window)")]
    ImageTooSmall {
        width: u32,
        height: u32,
        scale: f64,
        window: u32,
    },

    /// The scale factor leaves no output pixel.
    #[error("scale {scale}x leaves no output pixel for image ({width}x{height})")]
    NoOutputPixels { width: u32, height: u32, scale: f64 },

    /// The input file could not be read.
    #[error("failed to read '{path}': {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// `-` was given as the input, but standard input is attached to a
    /// terminal, so no image would ever arrive.
    #[error("standard input is a terminal; pipe an image in or pass an input file path")]
    StdinIsTerminal,

    /// The output file could not be written.
    #[error("failed to write '{path}': {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// The output path points at the input file, which would destroy the
    /// source image.
    #[error("output path '{path}' is the same file as the input; refusing to overwrite it")]
    InputEqualsOutput { path: PathBuf },

    /// The parent directory of the output file does not exist (or is not a
    /// directory). Checked before the input is decoded so a mistyped output
    /// path fails fast instead of after the whole downscale.
    #[error("output directory '{path}' does not exist")]
    OutputDirectoryMissing { path: PathBuf },

    /// The input image could not be decoded.
    #[error("failed to decode image: {0}")]
    Decode(#[from] image::ImageError),

    /// The output path has no supported image format.
    #[error("unsupported output format for '{path}'")]
    UnsupportedFormat { path: PathBuf },

    /// `--format` was given while the output is a file path; a file's format
    /// comes from its extension.
    #[error("--format only applies when the output is '-' (standard output)")]
    FormatWithFileOutput,

    /// The output image could not be encoded.
    #[error("failed to encode image: {0}")]
    Encode(#[source] image::ImageError),

    /// An ICC color conversion failed.
    #[error("ICC color conversion failed: {0}")]
    Icc(String),
}

pub type Result<T> = std::result::Result<T, Error>;
