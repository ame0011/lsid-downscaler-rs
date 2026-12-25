//! Geometry of the downscaling grid: window size, output dimensions, and the
//! input start position of every output pixel's window.
//!
//! Mirrors the reference implementation's interpretation of the paper, which
//! gives no pseudocode for non-integer factors: the neighborhood size is
//! `n = ceil(scale)`, output pixel `p` is anchored at `round(p * scale)` in the
//! input, and border windows are clamped rather than dropped. For an integer
//! scale the anchors are exactly `p * scale`, so behaviour is identical to an
//! `n x n` block partition.
//!
//! Scaling may also be anisotropic (a separate factor per axis, as when
//! targeting an exact output size whose aspect ratio differs from the input's):
//! each axis anchors with its own factor and the window is the maximum of the
//! two ceilings. A uniform scale is the `scale_x == scale_y` special case.

use crate::error::{Error, Result};

/// Validates a downscaling factor: it must be finite and greater than 1.
pub fn check_scale(scale: f64) -> Result<()> {
    if !scale.is_finite() || scale <= 1.0 {
        return Err(Error::InvalidScale(scale));
    }
    Ok(())
}

/// The length of the axis *not* being fixed, derived so that fixing
/// `specified_axis` to `specified` preserves the input's aspect ratio:
/// `round(other * specified / specified_axis)` (half up).
///
/// This backs the partial size targets ([`crate::data::Target::Width`] /
/// [`crate::data::Target::Height`], the CLI's `1280x` / `x720` forms): the
/// given axis is hit exactly and this derives the other. The result can be 0
/// when `specified` is too small relative to `other`; [`Geometry::new_for_size`]
/// then rejects it as an invalid target instead of distorting the aspect
/// ratio. `specified_axis` must be at least 1, which an image's dimensions
/// always are.
pub fn aspect_preserving_dimension(other: usize, specified: usize, specified_axis: usize) -> usize {
    round_half_up(other as f64 * specified as f64 / specified_axis as f64)
}

/// The downscaling grid for one image.
#[derive(Debug, Clone)]
pub struct Geometry {
    /// Neighborhood size `n = max(ceil(scale_x), ceil(scale_y))`; each output
    /// pixel averages an `n x n` window of input pixels. For a uniform scale
    /// this is `ceil(scale)`.
    pub window: usize,
    /// Output width `W2 = round(W / scale_x)`.
    pub out_width: usize,
    /// Output height `H2 = round(H / scale_y)`.
    pub out_height: usize,
    /// For each output column, the first input column of its `n x n` window.
    pub col_starts: Vec<usize>,
    /// For each output row, the first input row of its `n x n` window.
    pub row_starts: Vec<usize>,
}

impl Geometry {
    /// Builds the geometry for a `width x height` image at a uniform `scale`.
    pub fn new(width: usize, height: usize, scale: f64) -> Result<Self> {
        Self::from_scales(width, height, scale, scale)
    }

    /// Builds the geometry for a `width x height` image downscaled to exactly
    /// `target_width x target_height`.
    ///
    /// The per-axis factors are derived from the dimensions
    /// (`scale_x = width / target_width`, `scale_y = height / target_height`),
    /// so a target whose aspect ratio differs from the input's scales each axis
    /// by its own factor. Both target dimensions must be at least 1 and
    /// strictly smaller than the input's: this is a downscaler, so upscaling
    /// (or a pass-through axis) is rejected.
    pub fn new_for_size(
        width: usize,
        height: usize,
        target_width: usize,
        target_height: usize,
    ) -> Result<Self> {
        if target_width < 1 || target_height < 1 || target_width >= width || target_height >= height
        {
            return Err(Error::InvalidTargetSize {
                width: width as u32,
                height: height as u32,
                target_width: target_width as u32,
                target_height: target_height as u32,
            });
        }
        let geom = Self::from_scales(
            width,
            height,
            width as f64 / target_width as f64,
            height as f64 / target_height as f64,
        )?;
        // `round(target / (size / target))` is exactly `target` up to float
        // rounding, so the derived output dimensions already match; assert it
        // in debug builds so a future change cannot silently miss the target.
        debug_assert_eq!(geom.out_width, target_width);
        debug_assert_eq!(geom.out_height, target_height);
        Ok(geom)
    }

    /// Builds the geometry from per-axis downscaling factors.
    fn from_scales(width: usize, height: usize, scale_x: f64, scale_y: f64) -> Result<Self> {
        check_scale(scale_x)?;
        check_scale(scale_y)?;

        // The paper picks the ceiling of a non-integer factor as the
        // neighborhood size; for an integer scale n == scale. With two
        // factors the window must cover the larger one.
        let window = scale_x.ceil().max(scale_y.ceil()) as usize;
        if window > height || window > width {
            return Err(Error::ImageTooSmall {
                width: width as u32,
                height: height as u32,
                scale: scale_x.max(scale_y),
                window: window as u32,
            });
        }

        // Output size is round(H / scale_y) x round(W / scale_x) (half-up).
        let out_height = round_half_up(height as f64 / scale_y);
        let out_width = round_half_up(width as f64 / scale_x);
        if out_height < 1 || out_width < 1 {
            return Err(Error::NoOutputPixels {
                width: width as u32,
                height: height as u32,
                scale: scale_x.max(scale_y),
            });
        }

        let col_starts = block_starts(out_width, width, scale_x, window);
        let row_starts = block_starts(out_height, height, scale_y, window);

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

    #[test]
    fn anisotropic_scales_use_max_window_and_per_axis_anchors() {
        // 12x8 at scale_x 3, scale_y 2: window = max(3, 2) = 3, output 4x4.
        // Columns anchor at round(p*3) = 0,3,6,9 (9 = 12-3, exact); rows at
        // round(p*2) = 0,2,4,6, with 6 clamped to 8-3 = 5.
        let g = Geometry::from_scales(12, 8, 3.0, 2.0).unwrap();
        assert_eq!(g.window, 3);
        assert_eq!((g.out_width, g.out_height), (4, 4));
        assert_eq!(g.col_starts, vec![0, 3, 6, 9]);
        assert_eq!(g.row_starts, vec![0, 2, 4, 5]);
    }

    #[test]
    fn uniform_scales_are_the_anisotropic_special_case() {
        // from_scales(s, s) must reproduce `new` exactly.
        let a = Geometry::new(18, 7, 2.5).unwrap();
        let b = Geometry::from_scales(18, 7, 2.5, 2.5).unwrap();
        assert_eq!(a.window, b.window);
        assert_eq!(a.out_width, b.out_width);
        assert_eq!(a.out_height, b.out_height);
        assert_eq!(a.col_starts, b.col_starts);
        assert_eq!(a.row_starts, b.row_starts);
    }

    #[test]
    fn new_for_size_hits_exact_dimensions() {
        // 1000x1000 -> 333x333: the factor 1000/333 is not exactly
        // representable, but round(1000 / (1000/333)) is exactly 333.
        let g = Geometry::new_for_size(1000, 1000, 333, 333).unwrap();
        assert_eq!((g.out_width, g.out_height), (333, 333));
        // Anisotropic target: 16x8 -> 5x2, factors 3.2 and 4, window 4.
        let g = Geometry::new_for_size(16, 8, 5, 2).unwrap();
        assert_eq!((g.out_width, g.out_height), (5, 2));
        assert_eq!(g.window, 4);
    }

    #[test]
    fn new_for_size_rejects_non_downscale() {
        // Equal, larger, or zero in either axis: not a downscale target.
        for (tw, th) in [(8, 8), (16, 4), (4, 16), (9, 4), (4, 9), (0, 4), (4, 0)] {
            let err = Geometry::new_for_size(8, 8, tw, th).unwrap_err();
            assert!(
                matches!(err, Error::InvalidTargetSize { .. }),
                "target {tw}x{th} must be rejected, got {err:?}"
            );
        }
    }

    #[test]
    fn new_for_size_rejects_image_too_small_for_window() {
        // 16x8 -> 1x4: scale_x 16 needs a window of 16, which does not fit
        // the 8-row height.
        let err = Geometry::new_for_size(16, 8, 1, 4).unwrap_err();
        assert!(matches!(err, Error::ImageTooSmall { .. }));
    }

    #[test]
    fn aspect_preserving_dimension_scales_proportionally() {
        // Fixing the width of a 64x32 input to 16 derives height 32*16/64 = 8.
        assert_eq!(aspect_preserving_dimension(32, 16, 64), 8);
        // Fixing the height to 8 derives width 64*8/32 = 16.
        assert_eq!(aspect_preserving_dimension(64, 8, 32), 16);
        // Rounds half up like the rest of the geometry: 40*99/100 = 39.6 -> 40.
        assert_eq!(aspect_preserving_dimension(40, 99, 100), 40);
        // A specified axis too small for the other derives 0, which
        // `new_for_size` rejects as an invalid target.
        assert_eq!(aspect_preserving_dimension(10, 1, 1000), 0);
    }
}
