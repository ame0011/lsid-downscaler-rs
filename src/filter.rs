//! Co-occurrence guided kernel filtering (paper Section III-C).
//!
//! For each output pixel `p`, every input pixel `j` in the `n x n` window
//! mapped to `p` contributes with weight
//! `w_j = exp(alpha * Cnorm(G(p), I(j)))`, where `G(p)` is the quantised
//! guide value and `I(j)` the quantised input value. The output is the
//! weighted average of the *linear-light* input values:
//! `J(p) = sum(w_j * I_lin(j)) / sum(w_j)`.
//!
//! The exponential is precomputed per channel into [`WeightLut`], so the hot
//! loop is a table lookup, a multiply and an accumulate.

use num_traits::Float;
use rayon::prelude::*;

use crate::cooccurrence::WeightLut;
use crate::data::LinearImage;
use crate::geometry::Geometry;

/// Applies the guided kernel filter, returning linear-light output planes.
///
/// All filter arithmetic (weights, accumulator, division) happens in the
/// plane element type `T`; for `T = f64` the accumulation order is unchanged,
/// so the result is bit-identical to the previous implementation.
pub fn apply<T: Float + Send + Sync>(
    image: &LinearImage<T>,
    quantized: &[Vec<u8>],
    guide: &[Vec<u8>],
    weights: &WeightLut<T>,
    geom: &Geometry,
) -> Vec<Vec<T>> {
    let n = geom.window;
    let w = image.width;
    let ow = geom.out_width;

    let mut out = vec![vec![T::zero(); ow * geom.out_height]; image.channels()];
    for (c, out_plane) in out.iter_mut().enumerate() {
        let lin = &image.planes[c];
        let quant = &quantized[c];
        let g = &guide[c];
        let lut = &weights.tables[c];
        out_plane
            .par_chunks_mut(ow)
            .enumerate()
            .for_each(|(y2, row)| {
                let r0 = geom.row_starts[y2];
                for (x2, cell) in row.iter_mut().enumerate() {
                    let c0 = geom.col_starts[x2];
                    // Guide key for this output pixel; the LUT row base.
                    let lut_row = g[y2 * ow + x2] as usize * 256;
                    let mut acc = T::zero();
                    let mut wsum = T::zero();
                    for dy in 0..n {
                        let base = (r0 + dy) * w;
                        for dx in 0..n {
                            let j = base + c0 + dx;
                            let wt = lut[lut_row + quant[j] as usize];
                            acc = acc + wt * lin[j];
                            wsum = wsum + wt;
                        }
                    }
                    *cell = acc / wsum;
                }
            });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::quantize_planes;
    use crate::cooccurrence;
    use crate::cooccurrence::tests::naive_histogram;
    use crate::data::LinearImage;
    use crate::geometry::Geometry;

    fn make_image(w: usize, h: usize, f: impl Fn(usize, usize) -> f64) -> LinearImage<f64> {
        let mut plane = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                plane.push(f(x, y));
            }
        }
        LinearImage {
            width: w,
            height: h,
            planes: vec![plane.clone(), plane.clone(), plane.clone()],
        }
    }

    /// Literal reference: rebuild Cnorm with the naive Algorithm 1 histogram
    /// and compute exp on the fly, no LUT.
    fn naive_apply(
        image: &LinearImage<f64>,
        quantized: &[Vec<u8>],
        guide: &[Vec<u8>],
        alpha: f64,
        k: usize,
        geom: &Geometry,
    ) -> Vec<Vec<f64>> {
        let n = geom.window;
        let w = image.width;
        let ow = geom.out_width;
        let mut cnorm = vec![vec![0.0f64; 256 * 256]; 3];
        for c in 0..3 {
            let hist = naive_histogram(&quantized[c], w, image.height, k as i64);
            let mx = hist.iter().copied().max().unwrap();
            for (i, cell) in cnorm[c].iter_mut().enumerate() {
                *cell = hist[i] as f64 / mx as f64;
            }
        }
        let mut out = vec![vec![0.0; ow * geom.out_height]; 3];
        for c in 0..3 {
            for y2 in 0..geom.out_height {
                for x2 in 0..ow {
                    let g = guide[c][y2 * ow + x2] as usize;
                    let mut acc = 0.0;
                    let mut wsum = 0.0;
                    for dy in 0..n {
                        for dx in 0..n {
                            let j = (geom.row_starts[y2] + dy) * w + geom.col_starts[x2] + dx;
                            let i = quantized[c][j] as usize;
                            let wt = (alpha * cnorm[c][g * 256 + i]).exp();
                            acc += wt * image.planes[c][j];
                            wsum += wt;
                        }
                    }
                    out[c][y2 * ow + x2] = acc / wsum;
                }
            }
        }
        out
    }

    #[test]
    fn alpha_zero_is_box_average() {
        // With alpha = 0 every weight is exp(0) = 1: a plain n x n box average.
        let img = make_image(4, 4, |x, y| (y * 4 + x) as f64);
        let geom = Geometry::new(4, 4, 2.0).unwrap();
        let quantized = quantize_planes(&img);
        let guide = crate::guide::generate(&img, &geom);
        let weights = cooccurrence::learn(&quantized, 4, 4, 1, 0.0);
        let out = apply(&img, &quantized, &guide, &weights, &geom);
        // Output (0,0) = mean of the 2x2 block {0,1,4,5} = 2.5.
        assert!((out[0][0] - 2.5).abs() <= 1e-12);
        // Output (1,1) = mean of {10,11,14,15} = 12.5.
        assert!((out[0][geom.out_width + 1] - 12.5).abs() <= 1e-12);
    }

    #[test]
    fn constant_image_is_preserved() {
        let img = make_image(8, 8, |_, _| 100.0);
        let geom = Geometry::new(8, 8, 4.0).unwrap();
        let quantized = quantize_planes(&img);
        let guide = crate::guide::generate(&img, &geom);
        let weights = cooccurrence::learn(&quantized, 8, 8, 3, 5.0);
        let out = apply(&img, &quantized, &guide, &weights, &geom);
        for plane in &out {
            assert_eq!(plane.len(), 2 * 2);
            assert!(plane.iter().all(|&v| (v - 100.0).abs() <= 1e-9));
        }
    }

    #[test]
    fn matches_naive_reference() {
        // Small pseudo-random image through the full weight path.
        let w = 9usize;
        let h = 7usize;
        let img = make_image(w, h, |x, y| ((x * 53 + y * 97) % 256) as f64 + 0.5);
        let geom = Geometry::new(w, h, 3.0).unwrap();
        let quantized = quantize_planes(&img);
        let guide = crate::guide::generate(&img, &geom);
        let alpha = 2.5;
        let weights = cooccurrence::learn(&quantized, w, h, 2, alpha);
        let fast = apply(&img, &quantized, &guide, &weights, &geom);
        let slow = naive_apply(&img, &quantized, &guide, alpha, 2, &geom);
        for c in 0..3 {
            for i in 0..fast[c].len() {
                assert!(
                    (fast[c][i] - slow[c][i]).abs() <= 1e-9,
                    "channel {c} pixel {i}: {} vs {}",
                    fast[c][i],
                    slow[c][i]
                );
            }
        }
    }

    #[test]
    fn f32_matches_f64_reference() {
        // The same pseudo-random image in both precisions (the values are not
        // exactly representable as f32). u8 keys may flip by ±1 at rounding
        // boundaries and the accumulator rounds at f32 precision, but both
        // results must stay close to the f64 run.
        let w = 9usize;
        let h = 7usize;
        let img64 = make_image(w, h, |x, y| ((x * 53 + y * 97) % 256) as f64 / 3.0);
        let planes32: Vec<Vec<f32>> = img64
            .planes
            .iter()
            .map(|p| p.iter().map(|&v| v as f32).collect())
            .collect();
        let img32 = LinearImage {
            width: w,
            height: h,
            planes: planes32,
        };
        let geom = Geometry::new(w, h, 3.0).unwrap();

        let q64 = quantize_planes(&img64);
        let q32 = quantize_planes(&img32);
        let g64 = crate::guide::generate(&img64, &geom);
        let g32 = crate::guide::generate(&img32, &geom);
        for c in 0..3 {
            // Quantized keys are input-sized, guide keys output-sized.
            for i in 0..q64[c].len() {
                assert!(
                    (q64[c][i] as i32 - q32[c][i] as i32).unsigned_abs() <= 1,
                    "quantized key drift at channel {c} pixel {i}"
                );
            }
            for i in 0..g64[c].len() {
                assert!(
                    (g64[c][i] as i32 - g32[c][i] as i32).unsigned_abs() <= 1,
                    "guide key drift at channel {c} pixel {i}"
                );
            }
        }

        let alpha = 2.5;
        let weights64 = cooccurrence::learn::<f64>(&q64, w, h, 2, alpha);
        let weights32 = cooccurrence::learn::<f32>(&q32, w, h, 2, alpha);
        let out64 = apply(&img64, &q64, &g64, &weights64, &geom);
        let out32 = apply(&img32, &q32, &g32, &weights32, &geom);
        for c in 0..3 {
            for i in 0..out64[c].len() {
                assert!(
                    (out64[c][i] - f64::from(out32[c][i])).abs() <= 1e-3,
                    "channel {c} pixel {i}: {} vs {}",
                    out64[c][i],
                    out32[c][i]
                );
            }
        }
    }

    #[test]
    fn window_alignment_with_impulse() {
        // alpha = 0 (uniform weights): an impulse at (r, c) contributes V/n^2
        // to exactly the output pixel whose window contains (r, c).
        let w = 6usize;
        let h = 6usize;
        let v = 200.0;
        let img = make_image(w, h, |x, y| if x == 2 && y == 3 { v } else { 0.0 });
        let geom = Geometry::new(w, h, 2.0).unwrap();
        let quantized = quantize_planes(&img);
        let guide = crate::guide::generate(&img, &geom);
        let weights = cooccurrence::learn(&quantized, w, h, 1, 0.0);
        let out = apply(&img, &quantized, &guide, &weights, &geom);
        // Window for output (1, 1) covers rows 2..3, cols 2..3 -> contains
        // (2, 3): expected v / 4. All other output pixels: 0.
        let expected = v / 4.0;
        let hits: Vec<usize> = out[0]
            .iter()
            .enumerate()
            .filter(|(_, q)| q.abs() > 1e-9)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(hits, vec![geom.out_width + 1]);
        assert!((out[0][geom.out_width + 1] - expected).abs() <= 1e-9);
    }
}
