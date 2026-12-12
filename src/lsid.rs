//! Pipeline orchestration.
//!
//! The LSID pipeline (paper Section III) runs in three stages over a
//! linear-light image:
//!
//! 1. **Guide image** — a `(2n+1)x(2n+1)` uniform average of the input,
//!    sampled at the centre of every `n x n` block (`n = ceil(scale)`),
//!    quantized to 8-bit display intensities.
//! 2. **Co-occurrence profile learning** — a `256x256` matrix per channel
//!    counting how often intensity pairs occur within the `K`-neighbourhood,
//!    normalised by its maximum, then exponentiated into a lookup table.
//! 3. **Co-occurrence guided kernel filtering** — every input pixel in the
//!    window mapped to an output pixel is weighted by
//!    `exp(alpha * Cnorm(G(p), I(j)))`, and the output is the weighted
//!    average of the linear-light values.

use std::time::Instant;

use num_traits::Float;

use crate::color::quantize_planes;
use crate::data::{LinearImage, Options, Timings};
use crate::error::{Error, Result};

/// Run the LSID pipeline on a linear-light image.
///
/// The pipeline is generic over the plane element type `T` (`f64` or
/// `f32`); both are monomorphised at compile time, so there is no runtime
/// dispatch. The `f64` instantiation is bit-identical to the previous
/// implementation.
pub fn downscale<T: Float + Send + Sync>(
    image: &LinearImage<T>,
    options: &Options,
) -> Result<(LinearImage<T>, Timings)> {
    let geom = crate::geometry::Geometry::new(image.width, image.height, options.scale)?;
    // Non-finite alpha would make every weight NaN or infinite (a silent
    // black output), so it is rejected here, after the scale check to keep
    // the scale error's precedence.
    if !options.alpha.is_finite() {
        return Err(Error::InvalidAlpha(options.alpha));
    }

    let t0 = Instant::now();
    let guide = crate::guide::generate(image, &geom);
    let t_guide = t0.elapsed();

    let t1 = Instant::now();
    let quantized = quantize_planes(image);
    let weights = crate::cooccurrence::learn(
        &quantized,
        image.width,
        image.height,
        options.k,
        options.alpha,
    );
    let t_cooc = t1.elapsed();

    let t2 = Instant::now();
    let out = crate::filter::apply(image, &quantized, &guide, &weights, &geom);
    let t_filter = t2.elapsed();

    Ok((
        LinearImage {
            width: geom.out_width,
            height: geom.out_height,
            planes: out,
        },
        Timings {
            guide: t_guide,
            cooccurrence: t_cooc,
            filter: t_filter,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use crate::io;

    /// Non-finite alpha would turn every weight into NaN or infinity (a
    /// silent black output); `downscale` must reject it instead.
    #[test]
    fn rejects_non_finite_alpha() {
        let image = LinearImage {
            width: 8,
            height: 8,
            planes: vec![vec![100.0; 64]; 3],
        };
        for alpha in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let options = Options {
                scale: 2.0,
                alpha,
                k: 2,
            };
            match downscale(&image, &options) {
                Err(Error::InvalidAlpha(a)) => assert!(
                    (a.is_nan() && alpha.is_nan()) || a == alpha,
                    "InvalidAlpha payload {a} does not echo alpha {alpha}"
                ),
                other => panic!("alpha {alpha} must be rejected, got {other:?}"),
            }
        }
        // A finite alpha (including negatives) is accepted.
        let options = Options {
            scale: 2.0,
            alpha: -5.0,
            k: 2,
        };
        assert!(downscale(&image, &options).is_ok());
    }

    /// Measurement (not a pass/fail assertion): compares the f32 and f64
    /// pipelines on a real image and reports how far apart they drift.
    /// Ignored by default because it decodes a 1 MP test image; run with:
    ///
    /// cargo test --release -- --ignored --nocapture
    ///
    /// The image lives in `testdata/`, which `cargo package` excludes (see
    /// `exclude` in Cargo.toml), so this only runs from a git checkout.
    #[test]
    #[ignore]
    fn measure_f32_vs_f64_on_real_image() {
        let path = std::path::Path::new("testdata/anime.webp");
        let options = Options::default();

        let loaded64 = io::load_image::<f64>(path).unwrap();
        let (out64, t64) = downscale(&loaded64.image, &options).unwrap();
        let loaded32 = io::load_image::<f32>(path).unwrap();
        let (out32, t32) = downscale(&loaded32.image, &options).unwrap();

        fn rgb_of<T: Float>(image: &LinearImage<T>) -> Vec<u8> {
            let n = image.width * image.height;
            let mut rgb = vec![0u8; n * 3];
            for i in 0..n {
                for c in 0..3 {
                    rgb[i * 3 + c] = crate::color::quantize_intensity(
                        image.planes[c][i].to_f64().expect("float widens to f64"),
                    );
                }
            }
            rgb
        }

        let r64 = rgb_of(&out64);
        let r32 = rgb_of(&out32);
        assert_eq!(r64.len(), r32.len());
        let pixels = r64.len() / 3;
        let mut diff_pixels = 0usize;
        let mut max_diff = 0u32;
        for i in (0..r64.len()).step_by(3) {
            let d: u32 = (0..3)
                .map(|k| (r64[i + k] as i32 - r32[i + k] as i32).unsigned_abs())
                .max()
                .unwrap_or(0);
            if d > 0 {
                diff_pixels += 1;
                max_diff = max_diff.max(d);
            }
        }
        println!(
            "f32 vs f64: {diff_pixels}/{pixels} pixels differ ({:.3}%), max channel diff {max_diff}",
            100.0 * diff_pixels as f64 / pixels as f64
        );
        println!("timings f64: {t64:?}");
        println!("timings f32: {t32:?}");
    }
}
