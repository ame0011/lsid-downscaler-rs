//! Guide image generation (paper Section III-A / IV-D).
//!
//! The guide `G(p)` for output pixel `p` is the value of a `(2n+1)x(2n+1)`
//! uniform average filter of the linear-light input, sampled at the centre of
//! the `n x n` block mapped to `p`, where `n = ceil(scale)`. It acts as a
//! content-adaptive reference for the co-occurrence lookup.
//!
//! Boundary handling is SciPy's `reflect` mode (edge duplication): an index
//! `i` outside `[0, len)` maps to `-i - 1` below zero and `2*len - 1 - i` at
//! or above the far edge. The filter is evaluated only at the `H2 x W2` sample
//! points rather than over the whole image, which is cheaper for the large
//! factors LSID targets.

use num_traits::{Float, NumCast};
use rayon::prelude::*;

use crate::color::quantize_intensity;
use crate::data::LinearImage;
use crate::geometry::Geometry;

/// SciPy `reflect` boundary index: edge duplication.
#[inline]
fn reflect(i: i64, len: i64) -> usize {
    if i < 0 {
        (-i - 1) as usize
    } else if i >= len {
        (2 * len - 1 - i) as usize
    } else {
        i as usize
    }
}

/// Computes the 8-bit guide image for every output pixel.
///
/// Returns one plane of `out_width * out_height` values per channel. The
/// window average is accumulated in the plane element type `T`; for
/// `T = f64` the accumulation order is unchanged, so the guide stays
/// bit-identical to the previous implementation.
pub fn generate<T: Float + Send + Sync>(image: &LinearImage<T>, geom: &Geometry) -> Vec<Vec<u8>> {
    let n = geom.window as i64;
    // Centre offset of an n x n block (integer division, matches the
    // reference `(n - 1) // 2`).
    let off = ((geom.window - 1) / 2) as i64;
    let win = 2 * n + 1;
    let denom = NumCast::from((win * win) as f64).expect("window sizes fit in f64");
    let h = image.height as i64;
    let w = image.width as i64;
    let wu = w as usize;
    let ow = geom.out_width;

    let mut guide = vec![vec![0u8; ow * geom.out_height]; image.channels()];

    for (c, plane) in guide.iter_mut().enumerate() {
        let img = &image.planes[c];
        plane
            .par_chunks_mut(ow)
            .enumerate()
            .for_each(|(y2, row)| {
                let sy = (geom.row_starts[y2] as i64 + off).clamp(0, h - 1);
                // Rows of the (2n+1)-window around sy, reflected once per row
                // (shared by every output pixel in this row).
                let row_idx: Vec<usize> = (0..win)
                    .map(|dy| reflect(sy - n + dy, h))
                    .collect();
                for (x2, cell) in row.iter_mut().enumerate() {
                    let sx = (geom.col_starts[x2] as i64 + off).clamp(0, w - 1);
                    let mut sum = T::zero();
                    if sx >= n && sx + n < w {
                        // Interior sample: the window needs no column
                        // reflection, so each row contributes one contiguous
                        // slice. Elements still fold into `sum` in the same
                        // order as the reflected path, keeping the result
                        // bit-identical.
                        let start = (sx - n) as usize;
                        let end = start + win as usize;
                        for &ri in &row_idx {
                            let base = ri * wu;
                            for &v in &img[base + start..base + end] {
                                sum = sum + v;
                            }
                        }
                    } else {
                        for &ri in &row_idx {
                            let base = ri * wu;
                            for dx in 0..win {
                                let xi = reflect(sx - n + dx, w);
                                sum = sum + img[base + xi];
                            }
                        }
                    }
                    *cell = quantize_intensity((sum / denom).to_f64().expect("float widens to f64"));
                }
            });
    }

    guide
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::LinearImage;
    use crate::geometry::Geometry;

    #[test]
    fn reflect_matches_scipy() {
        // Empirically verified against scipy.ndimage uniform_filter mode
        // "reflect": [1,2,3,4,5] size 3 -> [1.333, 2, 3, 4, 4.667].
        assert_eq!(reflect(-1, 5), 0);
        assert_eq!(reflect(-2, 5), 1);
        assert_eq!(reflect(5, 5), 4);
        assert_eq!(reflect(6, 5), 3);
        assert_eq!(reflect(2, 5), 2);
        // Degenerate single-pixel axis.
        assert_eq!(reflect(-1, 1), 0);
        assert_eq!(reflect(1, 1), 0);
    }

    #[test]
    fn constant_image_guide_is_constant() {
        let v = 128.0;
        let img = LinearImage {
            width: 16,
            height: 16,
            planes: vec![vec![v; 16 * 16]; 3],
        };
        let geom = Geometry::new(16, 16, 4.0).unwrap();
        let guide = generate(&img, &geom);
        let expected = quantize_intensity(v);
        for plane in &guide {
            assert_eq!(plane.len(), 4 * 4);
            assert!(plane.iter().all(|&g| g == expected));
        }
    }

    #[test]
    fn guide_matches_manual_window_sum() {
        // 5x5 ramp, scale 2 -> window n=2, win=5, off=0. Output 3x3 (round(5/2)=3?
        // floor(2.5+0.5)=3). Check one interior sample against a hand sum.
        let w = 5usize;
        let h = 5usize;
        let mut plane = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                plane[y * w + x] = (y * w + x) as f64;
            }
        }
        let img = LinearImage {
            width: w,
            height: h,
            planes: vec![plane.clone(), plane.clone(), plane.clone()],
        };
        let geom = Geometry::new(w, h, 2.0).unwrap();
        assert_eq!(geom.out_width, 3);
        assert_eq!(geom.out_height, 3);
        let guide = generate(&img, &geom);

        // Interior output pixel (1,1): block start = (2,2), centre = (2,2)
        // (off = (2-1)/2 = 0). Window rows/cols 0..4, all in range. Sum of
        // 0..24 = 300, /25 = 12.
        let g = guide[0][geom.out_width + 1];
        assert_eq!(g as f64, quantize_intensity(300.0 / 25.0) as f64);
        assert_eq!(g, quantize_intensity(12.0));
    }

    #[test]
    fn guide_reflects_at_border() {
        // 3x3 image, scale 2 -> window 2, out round(3/2)=2. Sample (0,0) has
        // block start (0,0), centre (0,0), window rows/cols -2..2 reflected.
        let w = 3usize;
        let h = 3usize;
        // Distinct values so reflection is observable.
        let plane: Vec<f64> = (0..9).map(|i| i as f64).collect();
        let img = LinearImage {
            width: w,
            height: h,
            planes: vec![plane.clone(), plane.clone(), plane.clone()],
        };
        let geom = Geometry::new(w, h, 2.0).unwrap();
        let guide = generate(&img, &geom);
        // Centre (0,0): reflected rows for dy in -2..2 -> indices 1,0,0,1,2
        // (reflect(-2)=1, reflect(-1)=0). Same for cols. Sum over the 5x5
        // reflected window of values {0,1,2,3,4}:
        // row multiset [1,0,0,1,2], col multiset [1,0,0,1,2].
        // Sum = sum_{r in rows} sum_{c in cols} plane[r*3+c].
        let mut sum = 0.0;
        let rows = [1usize, 0, 0, 1, 2];
        let cols = [1usize, 0, 0, 1, 2];
        for &r in &rows {
            for &c in &cols {
                sum += plane[r * 3 + c];
            }
        }
        let expected = quantize_intensity(sum / 25.0);
        assert_eq!(guide[0][0], expected);
    }
}