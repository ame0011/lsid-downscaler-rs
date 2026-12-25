//! Property-based tests (proptest) for the public API.
//!
//! The fixed test suite (`src/*` unit tests, `tests/cli.rs`) checks specific
//! hand-picked cases; these properties check universal invariants over random
//! inputs: geometry must stay inside the image and hit the computed sizes,
//! every input combination must either produce an in-range image or return
//! one of the documented errors, and never panic or return NaN. The decoders
//! are not exercised here — arbitrary bytes would mostly fuzz the upstream
//! `image` crate; the synthetic `LinearImage`s target this crate's pipeline.

use lsid_downscaler::color::quantize_intensity;
use lsid_downscaler::geometry::Geometry;
use lsid_downscaler::{Error, LinearImage, Options, Target, downscale};
use num_traits::{Float, cast};
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;
use std::fmt::Debug;

/// Same rounding the geometry uses (`floor(x + 0.5)`), recomputed
/// independently here so a property compares the implementation against a
/// second derivation of the expected value rather than reusing its code.
fn round_half_up(x: f64) -> usize {
    (x + 0.5).floor() as usize
}

/// Invariants every successfully built `Geometry` must satisfy: a fitting
/// window, at least one output pixel, one start per output line, non-decreasing
/// anchors, and no window reaching past the image edge.
fn assert_geometry_invariants(g: &Geometry, width: usize, height: usize) -> TestCaseResult {
    prop_assert!(g.window >= 1);
    prop_assert!(g.window <= width && g.window <= height);
    prop_assert!(g.out_width >= 1 && g.out_height >= 1);
    prop_assert_eq!(g.col_starts.len(), g.out_width);
    prop_assert_eq!(g.row_starts.len(), g.out_height);
    for starts in [&g.col_starts, &g.row_starts] {
        let mut prev = 0usize;
        for &s in starts {
            prop_assert!(s >= prev, "anchors must be non-decreasing");
            prev = s;
        }
    }
    for &s in &g.col_starts {
        prop_assert!(s + g.window <= width, "column window must fit inside");
    }
    for &s in &g.row_starts {
        prop_assert!(s + g.window <= height, "row window must fit inside");
    }
    Ok(())
}

/// The largest image any strategy here generates; random pixel pools are
/// sliced to the actually generated dimensions.
const MAX_SIDE: usize = 48;

/// Build a `width x height` linear-light image from `bytes` (one u8 per
/// plane value, three planes, row-major). Random u8 values cover the whole
/// 0-255 linear range, including values a real sRGB file could never produce
/// as linear intensity.
fn image_from_bytes<T: Float + Send + Sync>(
    width: usize,
    height: usize,
    bytes: &[u8],
) -> LinearImage<T> {
    LinearImage {
        width,
        height,
        planes: bytes
            .chunks(width * height)
            .map(|chunk| {
                chunk
                    .iter()
                    .map(|&b| cast::<u8, T>(b).expect("u8 casts into any Float"))
                    .collect()
            })
            .collect(),
    }
}

/// A random small RGB image with both dimensions in `2..=MAX_SIDE`.
fn image_strategy<T: Float + Debug + Send + Sync>() -> BoxedStrategy<LinearImage<T>> {
    (
        2..=MAX_SIDE,
        2..=MAX_SIDE,
        prop::collection::vec(any::<u8>(), 3 * MAX_SIDE * MAX_SIDE),
    )
        .prop_map(|(w, h, bytes)| image_from_bytes::<T>(w, h, &bytes[..3 * w * h]))
        .boxed()
}

/// A random small image plus a target size strictly below it in both axes
/// (the window may still overflow the image, which must surface as
/// `ImageTooSmall`).
fn image_with_size_strategy() -> BoxedStrategy<(LinearImage<f64>, usize, usize)> {
    (
        2..=MAX_SIDE,
        2..=MAX_SIDE,
        prop::collection::vec(any::<u8>(), 3 * MAX_SIDE * MAX_SIDE),
        1usize..48,
        1usize..48,
    )
        .prop_map(|(w, h, bytes, tw_raw, th_raw)| {
            // Fold the raw draws into the strictly-smaller range 1..=w-1.
            let tw = tw_raw % (w - 1) + 1;
            let th = th_raw % (h - 1) + 1;
            (image_from_bytes::<f64>(w, h, &bytes[..3 * w * h]), tw, th)
        })
        .boxed()
}

/// A random small image plus a strictly-smaller target for one axis
/// (`by_width` selects which); the other axis is derived proportionally and
/// may end up as a pass-through or round to 0, which must surface as the
/// documented errors.
fn image_with_partial_size_strategy() -> BoxedStrategy<(LinearImage<f64>, bool, usize)> {
    (
        2..=MAX_SIDE,
        2..=MAX_SIDE,
        prop::collection::vec(any::<u8>(), 3 * MAX_SIDE * MAX_SIDE),
        any::<bool>(),
        1usize..48,
    )
        .prop_map(|(w, h, bytes, by_width, raw)| {
            // Fold the raw draw into the strictly-smaller range 1..=w-1
            // (or h-1) for the chosen axis.
            let axis = if by_width { w - 1 } else { h - 1 };
            let value = raw % axis + 1;
            (
                image_from_bytes::<f64>(w, h, &bytes[..3 * w * h]),
                by_width,
                value,
            )
        })
        .boxed()
}

proptest! {
    #[test]
    fn geometry_uniform_scale_invariants(
        width in 2usize..64,
        height in 2usize..64,
        scale in 1.0f64..64.0,
    ) {
        match Geometry::new(width, height, scale) {
            Ok(g) => {
                prop_assert_eq!(g.window, scale.ceil() as usize);
                prop_assert_eq!(g.out_width, round_half_up(width as f64 / scale));
                prop_assert_eq!(g.out_height, round_half_up(height as f64 / scale));
                assert_geometry_invariants(&g, width, height)?;
            }
            // Only the documented rejection reasons may appear: the boundary
            // `scale == 1.0`, and a window that does not fit the image.
            Err(e) => {
                prop_assert!(
                    matches!(e, Error::InvalidScale(_) | Error::ImageTooSmall { .. }),
                    "unexpected error {e}"
                );
            }
        }
    }

    #[test]
    fn geometry_rejects_every_invalid_scale(scale in any::<f64>()) {
        prop_assume!(!scale.is_finite() || scale <= 1.0);
        prop_assert!(
            matches!(Geometry::new(16, 16, scale), Err(Error::InvalidScale(_))),
            "scale {scale} must be rejected as InvalidScale"
        );
    }

    #[test]
    fn geometry_size_target_invariants(
        width in 2usize..64,
        height in 2usize..64,
        target_width in 1usize..64,
        target_height in 1usize..64,
    ) {
        match Geometry::new_for_size(width, height, target_width, target_height) {
            Ok(g) => {
                // The exact-dimension guarantee is only debug_assert-ed in
                // the library; check it in release mode too.
                prop_assert_eq!((g.out_width, g.out_height), (target_width, target_height));
                prop_assert!(target_width < width && target_height < height);
                assert_geometry_invariants(&g, width, height)?;
            }
            Err(e) => {
                prop_assert!(
                    matches!(
                        e,
                        Error::InvalidTargetSize { .. } | Error::ImageTooSmall { .. }
                    ),
                    "unexpected error {e}"
                );
            }
        }
    }

    #[test]
    fn quantize_intensity_is_total_and_clamped(linear in any::<f64>()) {
        // Totality over all f64 inputs: `any::<f64>()` includes NaN and the
        // infinities, and quantization must not panic for any of them.
        // Out-of-range linear values clamp to the display endpoints; NaN
        // reaches neither branch and only needs to stay panic-free.
        let q = quantize_intensity(linear);
        if linear < 0.0 {
            prop_assert_eq!(q, 0);
        } else if linear > 255.0 {
            prop_assert_eq!(q, 255);
        }
    }

    #[test]
    fn quantize_intensity_is_monotonic(a in any::<f64>(), b in any::<f64>()) {
        prop_assume!(a.is_finite() && b.is_finite());
        if a <= b {
            prop_assert!(quantize_intensity(a) <= quantize_intensity(b));
        }
    }
}

proptest! {
    // The pipeline is O(pixels * k^2) with random `k` up to 32; 32 cases
    // keeps the whole suite at roughly one second on debug builds.
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn downscale_valid_scale_target(
        image in image_strategy::<f64>(),
        scale in 1.05f64..8.0,
        alpha in -50.0f64..50.0,
    ) {
        let options = Options { target: Target::Scale(scale), alpha, k: None };
        match downscale(&image, &options) {
            Ok((out, _timings)) => {
                prop_assert_eq!(out.width, round_half_up(image.width as f64 / scale));
                prop_assert_eq!(out.height, round_half_up(image.height as f64 / scale));
                prop_assert_eq!(out.channels(), 3);
                for plane in &out.planes {
                    prop_assert_eq!(plane.len(), out.width * out.height);
                    for &v in plane {
                        prop_assert!(v.is_finite());
                        // The filter is a convex combination of input
                        // pixels (0..255), so the output must stay inside
                        // that range up to f64 rounding.
                        prop_assert!((0.0..=255.0 + 1e-6).contains(&v));
                    }
                }
            }
            Err(e) => {
                prop_assert!(matches!(e, Error::ImageTooSmall { .. }), "unexpected error {e}");
            }
        }
    }

    #[test]
    fn downscale_size_target_hits_exact_size(
        (image, target_width, target_height) in image_with_size_strategy(),
        alpha in -20.0f64..20.0,
    ) {
        let options = Options {
            target: Target::Size {
                width: target_width,
                height: target_height,
            },
            alpha,
            k: None,
        };
        match downscale(&image, &options) {
            Ok((out, _timings)) => {
                prop_assert_eq!((out.width, out.height), (target_width, target_height));
                prop_assert_eq!(out.channels(), 3);
                for plane in &out.planes {
                    prop_assert_eq!(plane.len(), target_width * target_height);
                    for &v in plane {
                        prop_assert!((0.0..=255.0 + 1e-6).contains(&v), "non-finite output {v}");
                    }
                }
            }
            Err(e) => {
                prop_assert!(matches!(e, Error::ImageTooSmall { .. }), "unexpected error {e}");
            }
        }
    }

    #[test]
    fn downscale_partial_size_targets(
        (image, by_width, value) in image_with_partial_size_strategy(),
        alpha in -20.0f64..20.0,
    ) {
        // The CLI's partial `--size` forms (`1280x` / `x720`): the given
        // axis is hit exactly and the other is derived proportionally.
        let target = if by_width {
            Target::Width(value)
        } else {
            Target::Height(value)
        };
        let options = Options { target, alpha, k: None };
        match downscale(&image, &options) {
            Ok((out, _timings)) => {
                let (w, h) = (image.width, image.height);
                if by_width {
                    prop_assert_eq!(out.width, value);
                    prop_assert_eq!(
                        out.height,
                        round_half_up(h as f64 * value as f64 / w as f64)
                    );
                } else {
                    prop_assert_eq!(out.height, value);
                    prop_assert_eq!(
                        out.width,
                        round_half_up(w as f64 * value as f64 / h as f64)
                    );
                }
                prop_assert_eq!(out.channels(), 3);
                for plane in &out.planes {
                    prop_assert_eq!(plane.len(), out.width * out.height);
                    for &v in plane {
                        prop_assert!((0.0..=255.0 + 1e-6).contains(&v), "non-finite output {v}");
                    }
                }
            }
            Err(e) => {
                // The derived axis can be a pass-through or round to 0
                // (InvalidTargetSize), or the window may not fit the image
                // (ImageTooSmall).
                prop_assert!(
                    matches!(e, Error::InvalidTargetSize { .. } | Error::ImageTooSmall { .. }),
                    "unexpected error {e}"
                );
            }
        }
    }

    #[test]
    fn downscale_f32_target_size_matches_f64(
        image in image_strategy::<f32>(),
        scale in 1.05f64..4.0,
    ) {
        // Only the geometry is precision-independent; this smoke test checks
        // the f32 monomorphisation runs and yields the same dimensions as
        // the f64 derivation.
        let options = Options { target: Target::Scale(scale), alpha: 5.0, k: None };
        match downscale(&image, &options) {
            Ok((out, _)) => {
                prop_assert_eq!(out.width, round_half_up(image.width as f64 / scale));
                prop_assert_eq!(out.height, round_half_up(image.height as f64 / scale));
                for plane in &out.planes {
                    for &v in plane {
                        // f32 accumulation has a looser tolerance than f64.
                        prop_assert!((0.0..=255.0 + 1e-2).contains(&v), "non-finite output {v}");
                    }
                }
            }
            Err(e) => {
                prop_assert!(matches!(e, Error::ImageTooSmall { .. }), "unexpected error {e}");
            }
        }
    }

    #[test]
    fn downscale_rejects_invalid_options_without_panicking(
        scale in any::<f64>(),
        alpha in any::<f64>(),
        k in 0usize..48,
    ) {
        // A fixed valid image: every failure here must come from the options,
        // and the error kind must match the documented validation order
        // (geometry first, then alpha).
        let image = LinearImage {
            width: 16,
            height: 16,
            planes: vec![vec![128.0f64; 16 * 16]; 3],
        };
        let options = Options { target: Target::Scale(scale), alpha, k: Some(k) };
        match downscale(&image, &options) {
            Ok((_, _)) => {
                prop_assert!(scale.is_finite() && scale > 1.0 && alpha.is_finite());
            }
            Err(e) => {
                if !scale.is_finite() || scale <= 1.0 {
                    prop_assert!(matches!(e, Error::InvalidScale(_)), "unexpected error {e}");
                } else if !alpha.is_finite() {
                    prop_assert!(
                        matches!(e, Error::InvalidAlpha(_) | Error::ImageTooSmall { .. }),
                        "unexpected error {e}"
                    );
                } else {
                    prop_assert!(matches!(e, Error::ImageTooSmall { .. }), "unexpected error {e}");
                }
            }
        }
    }
}
