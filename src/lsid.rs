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
use crate::data::{LinearImage, Options, Target, Timings};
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
    let geom = match options.target {
        Target::Scale(scale) => crate::geometry::Geometry::new(image.width, image.height, scale)?,
        Target::Size { width, height } => {
            crate::geometry::Geometry::new_for_size(image.width, image.height, width, height)?
        }
        // A partial size (one axis given, as in the CLI's `1280x` / `x720`
        // forms): derive the other axis proportionally so the output keeps
        // the input's aspect ratio, then resolve it exactly like a full
        // `Size` target. The derived axis can be 0 or fail to downscale;
        // `new_for_size` rejects both.
        Target::Width(width) => {
            let height =
                crate::geometry::aspect_preserving_dimension(image.height, width, image.width);
            crate::geometry::Geometry::new_for_size(image.width, image.height, width, height)?
        }
        Target::Height(height) => {
            let width =
                crate::geometry::aspect_preserving_dimension(image.width, height, image.height);
            crate::geometry::Geometry::new_for_size(image.width, image.height, width, height)?
        }
    };
    // Non-finite alpha would make every weight NaN or infinite (a silent
    // black output), so it is rejected here, after the target check to keep
    // the target error's precedence.
    if !options.alpha.is_finite() {
        return Err(Error::InvalidAlpha(options.alpha));
    }

    let t0 = Instant::now();
    let guide = crate::guide::generate(image, &geom);
    let t_guide = t0.elapsed();

    let t1 = Instant::now();
    let quantized = quantize_planes(image);
    // The paper recommends `K >= scale`; the window (the ceiling of the
    // factor) is the natural default that satisfies it for any target.
    let k = options.k.unwrap_or(geom.window);
    let weights =
        crate::cooccurrence::learn(&quantized, image.width, image.height, k, options.alpha);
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
                target: Target::Scale(2.0),
                alpha,
                k: Some(2),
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
            target: Target::Scale(2.0),
            alpha: -5.0,
            k: Some(2),
        };
        assert!(downscale(&image, &options).is_ok());
    }

    /// A flat image; any downscale of it stays flat, so output comparisons
    /// only need dimensions and plane equality.
    fn flat_image(width: usize, height: usize) -> LinearImage<f64> {
        LinearImage {
            width,
            height,
            planes: vec![vec![100.0; width * height]; 3],
        }
    }

    /// `Target::Size` must produce exactly the requested dimensions, even
    /// when the aspect ratio differs from the input's (each axis then scales
    /// by its own factor).
    #[test]
    fn size_target_produces_exact_dimensions() {
        let image = flat_image(16, 8);
        for (tw, th) in [(4, 2), (5, 2), (3, 7), (2, 2)] {
            let options = Options {
                target: Target::Size {
                    width: tw,
                    height: th,
                },
                alpha: 5.0,
                k: None,
            };
            let (out, _) = downscale(&image, &options).unwrap();
            assert_eq!(
                (out.width, out.height),
                (tw, th),
                "target {tw}x{th} must be hit exactly"
            );
        }
    }

    /// A size target that does not downscale (equal or larger in either axis,
    /// or zero) must be rejected.
    #[test]
    fn size_target_rejects_non_downscale() {
        let image = flat_image(8, 8);
        for (tw, th) in [(8, 8), (16, 4), (4, 16), (0, 4), (4, 0)] {
            let options = Options {
                target: Target::Size {
                    width: tw,
                    height: th,
                },
                alpha: 5.0,
                k: None,
            };
            assert!(
                matches!(
                    downscale(&image, &options),
                    Err(Error::InvalidTargetSize { .. })
                ),
                "target {tw}x{th} must be rejected"
            );
        }
    }

    /// `Target::Width` / `Target::Height` hit the given axis exactly and
    /// derive the other proportionally, preserving the input's aspect ratio
    /// (the CLI's partial `--size` forms).
    #[test]
    fn partial_size_targets_preserve_aspect_ratio() {
        let image = flat_image(16, 8);
        // Width 4: height = round(8 * 4 / 16) = 2 — the 16x8 input halved.
        let by_width = Options {
            target: Target::Width(4),
            alpha: 5.0,
            k: None,
        };
        let (out, _) = downscale(&image, &by_width).unwrap();
        assert_eq!((out.width, out.height), (4, 2));
        // Height 2: width = round(16 * 2 / 8) = 4.
        let by_height = Options {
            target: Target::Height(2),
            alpha: 5.0,
            k: None,
        };
        let (out, _) = downscale(&image, &by_height).unwrap();
        assert_eq!((out.width, out.height), (4, 2));
    }

    /// A partial size resolves to the same geometry as the equivalent full
    /// `Size` target, so the outputs must be bit-for-bit identical.
    #[test]
    fn partial_size_matches_full_size_bit_for_bit() {
        // Deterministic variation so the filter weights actually bite.
        let mut plane = Vec::with_capacity(16 * 8);
        for i in 0..16 * 8 {
            plane.push((i as f64 * 7.0) % 256.0);
        }
        let image = LinearImage {
            width: 16,
            height: 8,
            planes: vec![plane.clone(), plane.clone(), plane],
        };
        let full = Options {
            target: Target::Size {
                width: 4,
                height: 2,
            },
            alpha: 5.0,
            k: None,
        };
        let by_width = Options {
            target: Target::Width(4),
            alpha: 5.0,
            k: None,
        };
        let by_height = Options {
            target: Target::Height(2),
            alpha: 5.0,
            k: None,
        };
        let (a, _) = downscale(&image, &full).unwrap();
        let (b, _) = downscale(&image, &by_width).unwrap();
        let (c, _) = downscale(&image, &by_height).unwrap();
        assert_eq!(a.planes, b.planes);
        assert_eq!(a.planes, c.planes);
    }

    /// Partial sizes must still reject targets that do not downscale: a given
    /// axis at or beyond the input's, and a derived axis that fails to shrink
    /// because rounding lifts it to the input's dimension.
    #[test]
    fn partial_size_targets_reject_non_downscale() {
        let image = flat_image(8, 8);
        // Given axis equal to or larger than the input: not a downscale.
        for axis in [8usize, 16] {
            let options = Options {
                target: Target::Width(axis),
                alpha: 5.0,
                k: None,
            };
            assert!(
                matches!(
                    downscale(&image, &options),
                    Err(Error::InvalidTargetSize { .. })
                ),
                "width {axis} must be rejected on an 8x8 image"
            );
            let options = Options {
                target: Target::Height(axis),
                alpha: 5.0,
                k: None,
            };
            assert!(
                matches!(
                    downscale(&image, &options),
                    Err(Error::InvalidTargetSize { .. })
                ),
                "height {axis} must be rejected on an 8x8 image"
            );
        }
        // A derived axis that rounds up to the input's dimension is a
        // pass-through: on a 100x40 input, width 99 derives height
        // round(40 * 99 / 100) = 40, which must be rejected.
        let wide = flat_image(100, 40);
        let options = Options {
            target: Target::Width(99),
            alpha: 5.0,
            k: None,
        };
        assert!(matches!(
            downscale(&wide, &options),
            Err(Error::InvalidTargetSize { .. })
        ));
    }

    /// `k: None` must default to the geometry's window size: the output has
    /// to equal an explicit `k = window` run, for uniform and anisotropic
    /// targets alike.
    #[test]
    fn k_none_defaults_to_window_size() {
        let image = flat_image(16, 8);
        // Uniform scale 4 -> window ceil(4) = 4.
        let uniform_none = Options {
            target: Target::Scale(4.0),
            alpha: 5.0,
            k: None,
        };
        let uniform_some = Options {
            target: Target::Scale(4.0),
            alpha: 5.0,
            k: Some(4),
        };
        let (a, _) = downscale(&image, &uniform_none).unwrap();
        let (b, _) = downscale(&image, &uniform_some).unwrap();
        assert_eq!(a.planes, b.planes);

        // 16x8 -> 5x2: factors 3.2 and 4 -> window max(ceil 3.2, ceil 4) = 4.
        let size_none = Options {
            target: Target::Size {
                width: 5,
                height: 2,
            },
            alpha: 5.0,
            k: None,
        };
        let size_some = Options {
            target: Target::Size {
                width: 5,
                height: 2,
            },
            alpha: 5.0,
            k: Some(4),
        };
        let (c, _) = downscale(&image, &size_none).unwrap();
        let (d, _) = downscale(&image, &size_some).unwrap();
        assert_eq!(c.planes, d.planes);
    }

    /// A size target with the input's aspect ratio must agree bit-for-bit
    /// with the equivalent uniform scale.
    #[test]
    fn size_target_matches_equivalent_scale_bit_for_bit() {
        // Deterministic variation so the filter weights actually bite.
        let mut plane = Vec::with_capacity(16 * 16);
        for i in 0..16 * 16 {
            plane.push((i as f64 * 7.0) % 256.0);
        }
        let image = LinearImage {
            width: 16,
            height: 16,
            planes: vec![plane.clone(), plane.clone(), plane],
        };
        let by_scale = Options {
            target: Target::Scale(4.0),
            alpha: 5.0,
            k: None,
        };
        let by_size = Options {
            target: Target::Size {
                width: 4,
                height: 4,
            },
            alpha: 5.0,
            k: None,
        };
        let (a, _) = downscale(&image, &by_scale).unwrap();
        let (b, _) = downscale(&image, &by_size).unwrap();
        assert_eq!((a.width, a.height), (b.width, b.height));
        assert_eq!(a.planes, b.planes);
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
