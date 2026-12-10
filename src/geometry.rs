//! Geometry of the downscaling grid: window size, output dimensions, and the
//! input start position of every output pixel's window.
//!
//! Mirrors the reference implementation's interpretation of the paper, which
//! gives no pseudocode for non-integer factors: the neighborhood size is
//! `n = ceil(scale)`, output pixel `p` is anchored at `round(p * scale)` in the
//! input, and border windows are clamped rather than dropped. For an integer
//! scale the anchors are exactly `p * scale`, so behaviour is identical to an
//! `n x n` block partition.

use crate::error::{Error, Result};

/// Validates a downscaling factor: it must be finite and greater than 1.
pub fn check_scale(scale: f64) -> Result<()> {
    if !scale.is_finite() || scale <= 1.0 {
        return Err(Error::InvalidScale(scale));
    }
    Ok(())
}

/// The downscaling grid for one image.
#[derive(Debug, Clone)]
pub struct Geometry {
    /// Neighborhood size `n = ceil(scale)`; each output pixel averages an
    /// `n x n` window of input pixels.
    pub window: usize,
    /// Output width `W2 = round(W / scale)`.
    pub out_width: usize,
    /// Output height `H2 = round(H / scale)`.
    pub out_height: usize,
    /// For each output column, the first input column of its `n x n` window.
    pub col_starts: Vec<usize>,
    /// For each output row, the first input row of its `n x n` window.
    pub row_starts: Vec<usize>,
}

impl Geometry {
    /// Builds the geometry for a `width x height` image at `scale`.
    pub fn new(width: usize, height: usize, scale: f64) -> Result<Self> {
        check_scale(scale)?;

        // The paper picks the ceiling of a non-integer factor as the
        // neighborhood size; for an integer scale n == scale.
        let window = scale.ceil() as usize;
        if window > height || window > width {
            return Err(Error::ImageTooSmall {
                width: width as u32,
                height: height as u32,
                scale,
                window: window as u32,
            });
        }

        // Output size is round(H / scale) x round(W / scale) (half-up).
        let out_height = round_half_up(height as f64 / scale);
        let out_width = round_half_up(width as f64 / scale);
        if out_height < 1 || out_width < 1 {
            return Err(Error::NoOutputPixels {
                width: width as u32,
                height: height as u32,
                scale,
            });
        }

        let col_starts = block_starts(out_width, width, scale, window);
        let row_starts = block_starts(out_height, height, scale, window);

        Ok(Self {
            window,
            out_width,
            out_height,
            col_starts,
            row_starts,
        })
    }
}

/// `floor(x + 0.5)` — round half up, matching `np.floor(x + 0.5)`.
fn round_half_up(x: f64) -> usize {
    (x + 0.5).floor() as usize
}

/// First input pixel of the `n x n` window that feeds output pixel `p`.
///
/// Output pixel `p` covers the fractional footprint `[p*scale, (p+1)*scale)`,
/// so its window is anchored at `round(p*scale)`. The last windows are clamped
/// so they stay inside the image; for an integer scale the anchors are exactly
/// `p*scale`.
fn block_starts(count: usize, size: usize, scale: f64, n: usize) -> Vec<usize> {
    let last = size - n;
    (0..count)
        .map(|p| {
            let start = round_half_up(p as f64 * scale);
            start.min(last)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_scale_partitions_evenly() {
        let g = Geometry::new(10, 10, 2.0).unwrap();
        assert_eq!(g.window, 2);
        assert_eq!(g.out_width, 5);
        assert_eq!(g.out_height, 5);
        assert_eq!(g.col_starts, vec![0, 2, 4, 6, 8]);
        assert_eq!(g.row_starts, vec![0, 2, 4, 6, 8]);
    }

    #[test]
    fn integer_scale_matches_reference() {
        // 2040x1152 at 8.75 -> 233x132 (from the reference docstring).
        let g = Geometry::new(2040, 1152, 8.75).unwrap();
        assert_eq!(g.window, 9);
        assert_eq!(g.out_width, 233);
        assert_eq!(g.out_height, 132);
        // 2040x1152 at 9.5 -> 215x121.
        let g = Geometry::new(2040, 1152, 9.5).unwrap();
        assert_eq!(g.window, 10);
        assert_eq!(g.out_width, 215);
        assert_eq!(g.out_height, 121);
    }

    #[test]
    fn anchors_are_round_of_p_times_scale() {
        // scale 2.5 over 12 columns: round(p*2.5) = 0,3,5,8,10 -> clamped to
        // window 3, last start = 12-3 = 9.
        let g = Geometry::new(12, 3, 2.5).unwrap();
        assert_eq!(g.window, 3);
        assert_eq!(g.out_width, 5); // floor(12/2.5 + 0.5) = floor(5.3) = 5
        assert_eq!(g.col_starts, vec![0, 3, 5, 8, 9]);
    }

    #[test]
    fn integer_scale_tiles_without_clamping() {
        let g = Geometry::new(16, 4, 4.0).unwrap();
        assert_eq!(g.window, 4);
        assert_eq!(g.col_starts, vec![0, 4, 8, 12]);
        let last_start = *g.col_starts.last().unwrap();
        assert_eq!(last_start + g.window, 16);
    }

    #[test]
    fn border_windows_are_clamped_not_dropped() {
        // round(14/4) = 4 output columns, but the last anchor round(3*4) = 12
        // would overflow the image, so it is clamped to 14 - 4 = 10.
        let g = Geometry::new(14, 4, 4.0).unwrap();
        assert_eq!(g.col_starts, vec![0, 4, 8, 10]);
        for &s in &g.col_starts {
            assert!(s + g.window <= 14);
        }
    }

    #[test]
    fn rejects_small_image() {
        let err = Geometry::new(3, 3, 4.0).unwrap_err();
        assert!(matches!(err, Error::ImageTooSmall { .. }));
    }

    #[test]
    fn rejects_scale_larger_than_image() {
        // window = ceil(100) = 100 > 10 triggers ImageTooSmall; the
        // NoOutputPixels check is subsumed by the window check for scale > 1.
        let err = Geometry::new(10, 10, 100.0).unwrap_err();
        assert!(matches!(err, Error::ImageTooSmall { .. }));
    }

    #[test]
    fn rejects_bad_scale() {
        assert!(matches!(
            Geometry::new(10, 10, 1.0).unwrap_err(),
            Error::InvalidScale(_)
        ));
        assert!(matches!(
            Geometry::new(10, 10, 0.5).unwrap_err(),
            Error::InvalidScale(_)
        ));
        assert!(matches!(
            Geometry::new(10, 10, f64::NAN).unwrap_err(),
            Error::InvalidScale(_)
        ));
        assert!(matches!(
            Geometry::new(10, 10, f64::INFINITY).unwrap_err(),
            Error::InvalidScale(_)
        ));
    }

    #[test]
    fn non_integer_scale_overlaps_windows() {
        // For scale 2.5 with window 3, consecutive windows overlap by
        // n - scale = 0.5 pixels; anchors advance by round(p*2.5).
        let g = Geometry::new(18, 3, 2.5).unwrap();
        let diffs: Vec<usize> = g.col_starts.windows(2).map(|w| w[1] - w[0]).collect();
        // Anchors 0,3,5,8,10,13,15 -> diffs 3,2,3,2,3,2
        assert_eq!(diffs, vec![3, 2, 3, 2, 3, 2]);
    }
}
