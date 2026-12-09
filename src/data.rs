//! Core data types shared by the pipeline stages.

use std::time::Duration;

/// A linear-light RGB image. Each plane is `width * height` values in
/// row-major order on the 0-255 scale (the same scale the sRGB transfer
/// functions in [`crate::color`] operate on).
#[derive(Debug, Clone)]
pub struct LinearImage {
    pub width: usize,
    pub height: usize,
    /// Three planes (R, G, B), each `width * height` values, row-major.
    pub planes: Vec<Vec<f64>>,
}

impl LinearImage {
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
    /// Co-occurrence weight strength. Larger values make the normalised
    /// co-occurrence value dominate the weight; near 0 the weighting becomes
    /// uniform (a box average).
    pub alpha: f64,
    /// Neighbourhood size `K` for co-occurrence learning. The paper recommends
    /// `K >= scale`; the reference default is 3.
    pub k: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            scale: 4.0,
            alpha: 5.0,
            k: 3,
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