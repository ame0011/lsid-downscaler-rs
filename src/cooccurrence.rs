//! Co-occurrence profile learning (paper Section III-B).
//!
//! For each channel, `C(a, b)` counts how often the intensity pair `(a, b)`
//! occurs within the `K`-neighbourhood `S(i) = i + [-K, K]^2` of any pixel
//! (ordered pairs, clipped at the image border, self-pairs included). The
//! matrix is normalised by its maximum, giving `Cnorm` in `[0, 1]`, and
//! exponentiated into `exp(alpha * Cnorm)` so the filter can weight pixels
//! with a table lookup instead of an `exp` call.

use rayon::prelude::*;

/// Per-channel `exp(alpha * Cnorm)` lookup tables, each `256 * 256` values
/// indexed by `guide * 256 + input`.
pub struct WeightLut {
    pub tables: Vec<Vec<f64>>,
}

/// Learns the co-occurrence profile from the quantised (8-bit) image planes.
///
/// `quantized` holds one `width * height` plane per channel. `k` is the
/// neighbourhood half-size; the paper recommends `k >= scale`.
pub fn learn(quantized: &[Vec<u8>], width: usize, height: usize, k: usize, alpha: f64) -> WeightLut {
    let tables = (0..quantized.len())
        .map(|c| {
            let hist = histogram(&quantized[c], width, height, k);
            normalize_to_exp_lut(&hist, alpha)
        })
        .collect();
    WeightLut { tables }
}

/// Counts ordered intensity pairs within the `K`-neighbourhood.
///
/// Offsets that cannot produce an in-range pair (|dy| >= height or
/// |dx| >= width) contribute nothing, so `k` is clamped to the largest useful
/// offset; this also guards against overflow for absurd `k`.
fn histogram(ch: &[u8], width: usize, height: usize, k: usize) -> Vec<u64> {
    let w = width as i64;
    let h = height as i64;
    let k_eff = k.min(height.max(width).saturating_sub(1)) as i64;
    let per_axis = 2 * k_eff + 1;
    let total_offsets = per_axis * per_axis;

    (0..total_offsets)
        .into_par_iter()
        .fold(
            || vec![0u64; 256 * 256],
            |mut hist, idx| {
                let dy = idx / per_axis - k_eff;
                let dx = idx % per_axis - k_eff;
                accumulate_offset(&mut hist, ch, w, h, dy, dx);
                hist
            },
        )
        .reduce(
            || vec![0u64; 256 * 256],
            |mut a, b| {
                for (slot, &count) in a.iter_mut().zip(b.iter()) {
                    *slot += count;
                }
                a
            },
        )
}

/// Adds the ordered pairs `(ch[y, x], ch[y+dy, x+dx])` for every position
/// where both pixels are inside the image.
fn accumulate_offset(hist: &mut [u64], ch: &[u8], w: i64, h: i64, dy: i64, dx: i64) {
    // Ranges where both (y, x) and (y+dy, x+dx) are in bounds; empty when the
    // offset reaches past the border (mirrors the reference's clamped slices).
    let y0 = (-dy).clamp(0, h) as usize;
    let y1 = (h - dy).clamp(0, h) as usize;
    let x0 = (-dx).clamp(0, w) as usize;
    let x1 = (w - dx).clamp(0, w) as usize;
    let wu = w as usize;
    for y in y0..y1 {
        let base = y * wu;
        let nbase = (y as i64 + dy) as usize * wu;
        for x in x0..x1 {
            let nidx = (x as i64 + dx) as usize;
            hist[ch[base + x] as usize * 256 + ch[nbase + nidx] as usize] += 1;
        }
    }
}

/// `Cnorm = C / max(C)`, then `exp(alpha * Cnorm)` per entry. An all-zero
/// matrix (no pairs at all) yields uniform weights, matching the reference.
fn normalize_to_exp_lut(hist: &[u64], alpha: f64) -> Vec<f64> {
    let mx = hist.iter().copied().max().unwrap_or(0);
    hist.iter()
        .map(|&count| {
            let cnorm = if mx == 0 { 0.0 } else { count as f64 / mx as f64 };
            (alpha * cnorm).exp()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference histogram: literal Algorithm 1 double loop (pixel-major,
    /// then neighbourhood offsets), independent of the offset-major order
    /// used by `histogram`.
    fn naive_histogram(ch: &[u8], width: usize, height: usize, k: i64) -> Vec<u64> {
        let mut hist = vec![0u64; 256 * 256];
        for y in 0..height {
            for x in 0..width {
                let a = ch[y * width + x];
                for dy in -k..=k {
                    for dx in -k..=k {
                        let ny = y as i64 + dy;
                        let nx = x as i64 + dx;
                        if ny >= 0 && ny < height as i64 && nx >= 0 && nx < width as i64 {
                            hist[a as usize * 256 + ch[ny as usize * width + nx as usize] as usize] += 1;
                        }
                    }
                }
            }
        }
        hist
    }

    #[test]
    fn single_pixel_image() {
        // Only self-pairs are possible: C(5,5) = 1, everything else 0.
        let ch = vec![5u8];
        let hist = histogram(&ch, 1, 1, 3);
        assert_eq!(hist[5 * 256 + 5], 1);
        assert_eq!(hist.iter().sum::<u64>(), 1);
    }

    #[test]
    fn zero_neighbourhood_counts_self_pairs() {
        // K = 0: only the (0,0) offset, i.e. C(a, a) = occurrences of a.
        let ch = vec![2u8, 2, 7, 2];
        let hist = histogram(&ch, 2, 2, 0);
        assert_eq!(hist[2 * 256 + 2], 3);
        assert_eq!(hist[7 * 256 + 7], 1);
        assert_eq!(hist.iter().sum::<u64>(), 4);
    }

    #[test]
    fn matches_naive_reference() {
        // Random-ish 7x5 image, several K values.
        let w = 7usize;
        let h = 5usize;
        let ch: Vec<u8> = (0..w * h)
            .map(|i| ((i * 37 + (i / w) * 11) % 256) as u8)
            .collect();
        for k in 0..=3usize {
            let fast = histogram(&ch, w, h, k);
            let slow = naive_histogram(&ch, w, h, k as i64);
            assert_eq!(fast, slow, "histogram mismatch for K={k}");
        }
    }

    #[test]
    fn border_pairs_are_clipped_not_wrapped() {
        // K large enough to reach past the border: pairs must not wrap.
        let ch = vec![1u8, 2, 3, 4];
        let hist = histogram(&ch, 4, 1, 5);
        // Only self-pairs survive within a 1-row image? No: horizontal pairs
        // within K=5 cover the whole row. Check total = 4 pixels * 9 valid
        // neighbours each... compute via naive for certainty.
        let slow = naive_histogram(&ch, 4, 1, 5);
        assert_eq!(hist, slow);
        // And nothing referenced out-of-range bins.
        assert_eq!(hist.iter().sum::<u64>(), slow.iter().sum::<u64>());
    }

    #[test]
    fn exp_lut_matches_manual_formula() {
        let ch = vec![1u8, 1, 2, 3];
        let alpha = 5.0;
        let hist = histogram(&ch, 2, 2, 1);
        let lut = normalize_to_exp_lut(&hist, alpha);
        let mx = hist.iter().copied().max().unwrap();
        for (i, &entry) in lut.iter().enumerate() {
            let cnorm = hist[i] as f64 / mx as f64;
            let expected = (alpha * cnorm).exp();
            assert!((entry - expected).abs() <= 1e-12, "LUT mismatch at {i}");
        }
        // The max-count entry maps to exp(alpha).
        let max_idx = hist.iter().enumerate().max_by_key(|&(_, &c)| c).unwrap().0;
        assert!((lut[max_idx] - alpha.exp()).abs() <= 1e-12);
    }

    #[test]
    fn empty_matrix_gives_uniform_weights() {
        // Unreachable for real images (self-pairs always exist) but must not
        // panic and must yield weight 1 everywhere.
        let hist = vec![0u64; 256 * 256];
        let lut = normalize_to_exp_lut(&hist, 5.0);
        assert!(lut.iter().all(|&w| w == 1.0));
    }
}