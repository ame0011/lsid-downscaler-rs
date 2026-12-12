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

/// Downscaling parameters.
#[derive(Debug, Clone)]
pub struct Options {
    /// Downscaling factor; must be finite and greater than 1. Fractional
    /// values are accepted (e.g. `4` or `8.75`).
    pub scale: f64,
    /// Co-occurrence weight strength; must be finite. Larger values make the
    /// normalised co-occurrence value dominate the weight; near 0 the
    /// weighting becomes uniform (a box average). Negative values invert the
    /// weighting: the weight is `exp(alpha * Cnorm)`, so a negative `alpha`
    /// gives rare colours the highest weights instead of common ones. At
    /// least 1 is recommended.
    pub alpha: f64,
    /// Neighbourhood size `K` for co-occurrence learning. The paper recommends
    /// `K >= scale`; the reference default is 3. The CLI defaults to
    /// `ceil(scale)` when `--k` is omitted.
    pub k: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            scale: 4.0,
            alpha: 5.0,
            // `K >= scale` per the paper's recommendation for the default
            // scale of 4 (the CLI adapts the default to `ceil(scale)`).
            k: 4,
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
