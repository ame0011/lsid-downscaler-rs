//! Core data types shared by the pipeline stages.

use std::time::Duration;

use num_traits::Float;

/// A linear-light RGB image. Each plane is `width * height` values in
/// row-major order on the 0-255 scale (the same scale the sRGB transfer
/// functions in [`crate::color`] operate on).
///
/// The element type `T` selects the floating-point precision of the pixel
/// storage and of the filter arithmetic; `f64` matches the reference
/// implementation, `f32` halves the memory footprint at a small precision
/// cost (see `--precision` in the CLI).
#[derive(Debug, Clone)]
pub struct LinearImage<T: Float> {
    pub width: usize,
    pub height: usize,
    /// Three planes (R, G, B), each `width * height` values, row-major.
    pub planes: Vec<Vec<T>>,
}

impl<T: Float> LinearImage<T> {
    /// Number of channels (always 3 for RGB).
    pub fn channels(&self) -> usize {
        self.planes.len()
    }
}

/// What to downscale an image to.
#[derive(Debug, Clone)]
pub enum Target {
    /// A uniform downscaling factor; must be finite and greater than 1.
    /// Fractional values are accepted (e.g. `4` or `8.75`).
    Scale(f64),
    /// An exact output size. The per-axis factors are derived from the input
    /// size, so a target whose aspect ratio differs from the input's scales
    /// each axis by its own factor (stretching the image). Both dimensions
    /// must be at least 1 and strictly smaller than the input's.
    Size { width: usize, height: usize },
    /// An exact output width; the height follows proportionally, so the
    /// output preserves the input's aspect ratio (unlike [`Target::Size`]).
    /// The width must be at least 1 and strictly smaller than the input's;
    /// `downscale` derives the height from the decoded image's dimensions.
    Width(usize),
    /// An exact output height; the width follows proportionally, so the
    /// output preserves the input's aspect ratio (unlike [`Target::Size`]).
    /// The height must be at least 1 and strictly smaller than the input's;
    /// `downscale` derives the width from the decoded image's dimensions.
    Height(usize),
}

/// Downscaling parameters.
#[derive(Debug, Clone)]
pub struct Options {
    /// What to downscale to: a uniform factor, exact output dimensions, or
    /// one exact dimension with the other derived to keep the aspect ratio.
    pub target: Target,
    /// Co-occurrence weight strength; must be finite. Larger values make the
    /// normalised co-occurrence value dominate the weight; near 0 the
    /// weighting becomes uniform (a box average). Negative values invert the
    /// weighting: the weight is `exp(alpha * Cnorm)`, so a negative `alpha`
    /// gives rare colours the highest weights instead of common ones. At
    /// least 1 is recommended.
    pub alpha: f64,
    /// Neighbourhood size `K` for co-occurrence learning. The paper recommends
    /// `K >= scale`; the reference default is 3. When `None`, `downscale`
    /// defaults `K` to the geometry's window size (`ceil(scale)` for uniform
    /// scaling, the maximum of the per-axis ceilings otherwise), which is also
    /// what the CLI uses when `--k` is omitted.
    pub k: Option<usize>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            target: Target::Scale(4.0),
            alpha: 5.0,
            // `K` defaults to the window size inside `downscale`, which is
            // `ceil(4.0) = 4` for the default scale — the value the CLI used
            // before `K` became derivable.
            k: None,
        }
    }
}

/// Wall-clock time spent in each pipeline stage.
#[derive(Debug, Clone, Default)]
pub struct Timings {
    pub guide: Duration,
    pub cooccurrence: Duration,
    pub filter: Duration,
}

impl Timings {
    pub fn total(&self) -> Duration {
        self.guide + self.cooccurrence + self.filter
    }
}
