//! sRGB transfer functions, 8-bit display-domain quantization, and ICC
//! profile conversion via Little CMS (the same engine Pillow uses).
//!
//! The co-occurrence matrix is defined on 8-bit intensity values, so the
//! lookup keys (guide values and input pixel values) are quantized in the
//! display domain rather than in linear light: quantizing linear values
//! collapses the shadow range (sRGB 0-63 fits into only 14 linear integers),
//! which flattens the co-occurrence rows and degrades the filter toward a
//! box average in dark areas. The weighted average itself stays in linear
//! light.

use num_traits::{Float, NumCast};
use rayon::prelude::*;

use crate::data::LinearImage;
use crate::error::{Error, Result};

/// sRGB transfer function (EOTF). `v` is in [0, 1].
pub fn srgb_to_linear(v: f64) -> f64 {
    if v < 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// sRGB inverse transfer function (ETRF). `v` is in [0, 1].
pub fn srgb_from_linear(v: f64) -> f64 {
    if v < 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// 256-entry lookup table for the sRGB EOTF over 8-bit inputs.
///
/// `lut[b]` equals `srgb_to_linear(b as f64 / 255.0) * 255.0` bit for bit,
/// so [`crate::io::load_image`] can linearise a whole image with table
/// lookups instead of millions of `powf` calls.
pub fn srgb_to_linear_lut() -> [f64; 256] {
    let mut lut = [0.0f64; 256];
    for (b, slot) in lut.iter_mut().enumerate() {
        *slot = srgb_to_linear(b as f64 / 255.0) * 255.0;
    }
    lut
}

/// Quantize a linear-light value (0-255 scale) to an 8-bit display intensity.
///
/// These are the integer keys the co-occurrence matrix is indexed by, so the
/// conversion to the display domain happens before rounding. Rounding is
/// round-half-to-even to match `np.round` in the reference implementation.
pub fn quantize_intensity(linear: f64) -> u8 {
    let v = linear.clamp(0.0, 255.0) / 255.0;
    let srgb = srgb_from_linear(v) * 255.0;
    srgb.round_ties_even().clamp(0.0, 255.0) as u8
}

/// Quantize every plane of a linear-light image to 8-bit display intensities.
///
/// The transfer function is always evaluated in `f64` (the plane element is
/// widened first), so the quantisation itself is precision-mode independent;
/// only the stored plane values differ between `f32` and `f64` runs.
///
/// Each pixel is quantised independently, so the planes are processed in
/// parallel; the result is order-stable and bit-identical to a serial loop.
///
/// # Fast path
///
/// Planes produced by [`crate::io::load_image`] store exact members of the
/// linearisation LUT (see [`srgb_to_linear_lut`]), so the source byte can be
/// recovered by an exact table lookup instead of evaluating the ETRF `powf`
/// per pixel: [`quantize_search_keys`] lists the LUT members cast through `T`
/// (strictly increasing), a branchless binary search finds the member equal
/// to the plane value, and the stored result is `quantize_intensity` of that
/// key, so a hit is bit-identical to the reference evaluation by
/// construction. Values that are not exact LUT members — library callers can
/// pass arbitrary planes — fall back to the reference path, keeping the
/// function bit-exact for all inputs.
pub fn quantize_planes<T: Float + Send + Sync>(image: &LinearImage<T>) -> Vec<Vec<u8>> {
    let keys = quantize_search_keys::<T>();
    let key_bytes: Vec<u8> = keys.iter().map(|&k| quantize_intensity(k)).collect();
    image
        .planes
        .par_iter()
        .map(|plane| {
            plane
                .par_iter()
                .map(|&v| {
                    let vf = v.to_f64().expect("float widens to f64");
                    match exact_lut_index(&keys, vf) {
                        Some(b) => key_bytes[b],
                        None => quantize_intensity(vf),
                    }
                })
                .collect()
        })
        .collect()
}

/// The linearisation LUT members as `f64`, cast through `T` and widened back
/// the way [`quantize_planes`] reads plane values, so `io::load_image` output
/// matches key-for-key. Strictly increasing in `b`.
fn quantize_search_keys<T: Float>() -> [f64; 256] {
    let lut = srgb_to_linear_lut();
    let mut keys = [0f64; 256];
    for (b, slot) in keys.iter_mut().enumerate() {
        let cast: T = NumCast::from(lut[b]).expect("EOTF output fits any Float");
        *slot = cast.to_f64().expect("float widens to f64");
    }
    keys
}

/// Index of the exact LUT member equal to `v`, via the largest key `<= v`
/// plus an equality check. The value comparison feeds a select (cmov) only,
/// so the search costs no branch mispredictions; the invariant
/// `i + 2 * step <= 256` keeps every `j = i + step` in bounds.
#[inline]
fn exact_lut_index(keys: &[f64; 256], v: f64) -> Option<usize> {
    let mut i = 0usize;
    let mut step = 128;
    while step > 0 {
        let j = i + step;
        i = if keys[j] <= v { j } else { i };
        step /= 2;
    }
    if keys[i] == v { Some(i) } else { None }
}

/// Convert RGB8 bytes from the color space described by an embedded ICC
/// profile to sRGB, in place (PERCEPTUAL intent, matching Pillow's
/// `ImageCms.profileToProfile` defaults).
pub fn icc_to_srgb(icc: &[u8], rgb: &mut [u8]) -> Result<()> {
    let input = lcms2::Profile::new_icc(icc).map_err(|e| Error::Icc(e.to_string()))?;
    let srgb = lcms2::Profile::new_srgb();
    let transform = lcms2::Transform::new(
        &input,
        lcms2::PixelFormat::RGB_8,
        &srgb,
        lcms2::PixelFormat::RGB_8,
        lcms2::Intent::Perceptual,
    )
    .map_err(|e| Error::Icc(e.to_string()))?;
    let mut dst = vec![0u8; rgb.len()];
    transform.transform_pixels(rgb, &mut dst);
    rgb.copy_from_slice(&dst);
    Ok(())
}

/// Convert RGB8 bytes from sRGB to the color space described by an ICC
/// profile, in place (PERCEPTUAL intent).
pub fn icc_from_srgb(icc: &[u8], rgb: &mut [u8]) -> Result<()> {
    let srgb = lcms2::Profile::new_srgb();
    let output = lcms2::Profile::new_icc(icc).map_err(|e| Error::Icc(e.to_string()))?;
    let transform = lcms2::Transform::new(
        &srgb,
        lcms2::PixelFormat::RGB_8,
        &output,
        lcms2::PixelFormat::RGB_8,
        lcms2::Intent::Perceptual,
    )
    .map_err(|e| Error::Icc(e.to_string()))?;
    let mut dst = vec![0u8; rgb.len()];
    transform.transform_pixels(rgb, &mut dst);
    rgb.copy_from_slice(&dst);
    Ok(())
}

#[cfg(test)]
mod tests {
    // The reference values below are exact 8-bit/transfer-function results from
    // the NumPy reference implementation; they intentionally carry full f64
    // precision so the parity assertions stay tight.
    #![allow(clippy::excessive_precision)]

    use super::*;

    /// Reference values computed with the Python reference implementation
    /// (NumPy), see `srgb_to_linear` / `srgb_from_linear` / `quantize_intensity`
    /// in lsid_downscaler.py.
    #[test]
    fn srgb_to_linear_matches_reference() {
        let cases: &[(f64, f64)] = &[
            (0.0, 0.0),
            (0.04044, 0.0031300309597523217),
            (0.04045, 0.0031308072830676845),
            (0.5, 0.21404114048223255),
            (1.0, 1.0),
        ];
        for &(v, expected) in cases {
            let got = srgb_to_linear(v);
            assert!(
                (got - expected).abs() <= 1e-15,
                "srgb_to_linear({v}) = {got}, expected {expected}"
            );
        }
    }

    #[test]
    fn srgb_to_linear_lut_matches_function() {
        let lut = srgb_to_linear_lut();
        for (b, &entry) in lut.iter().enumerate() {
            let expected = srgb_to_linear(b as f64 / 255.0) * 255.0;
            assert_eq!(entry, expected, "LUT mismatch at byte {b}");
        }
    }

    #[test]
    fn srgb_from_linear_matches_reference() {
        let cases: &[(f64, f64)] = &[
            (0.0, 0.0),
            (0.0031307, 0.040448644),
            (0.0031308, 0.040449907482690138),
            (0.5, 0.73535698305244945),
            (1.0, 0.99999999999999989),
        ];
        for &(v, expected) in cases {
            let got = srgb_from_linear(v);
            assert!(
                (got - expected).abs() <= 1e-15,
                "srgb_from_linear({v}) = {got}, expected {expected}"
            );
        }
    }

    #[test]
    fn transfer_functions_round_trip() {
        for v in [0.0, 0.01, 0.04045, 0.1, 0.5, 0.9, 1.0] {
            let back = srgb_from_linear(srgb_to_linear(v));
            assert!(
                (back - v).abs() <= 1e-12,
                "round trip failed for {v}: {back}"
            );
        }
    }

    #[test]
    fn quantize_intensity_matches_reference() {
        let cases: &[(f64, u8)] = &[
            (0.0, 0),
            (0.5, 6),
            (100.0, 168),
            (127.4, 187),
            (127.5, 188),
            (127.6, 188),
            (128.5, 188),
            (254.5, 255),
            (255.0, 255),
            // Clamping outside [0, 255].
            (256.0, 255),
            (-1.0, 0),
        ];
        for &(v, expected) in cases {
            let got = quantize_intensity(v);
            assert_eq!(
                got, expected,
                "quantize_intensity({v}) = {got}, expected {expected}"
            );
        }
    }

    #[test]
    fn quantize_rounds_half_to_even() {
        // np.round(0.5) = 0, np.round(1.5) = 2, np.round(2.5) = 2, ...
        // ETRF maps linear 0.5 -> srgb 0.5 exactly? No: find linear values whose
        // srgb lands exactly on a half integer is impractical; instead verify the
        // primitive directly through the sRGB domain: ETRF(x) * 255 == k + 0.5 is
        // what matters. Here we check the two documented boundary cases from the
        // reference table above plus the half-even property via round_ties_even.
        assert_eq!((0.5f64).round_ties_even(), 0.0);
        assert_eq!(1.5f64.round_ties_even(), 2.0);
        assert_eq!(2.5f64.round_ties_even(), 2.0);
        assert_eq!(3.5f64.round_ties_even(), 4.0);
        // Reference: linear 127.5 -> srgb 187.516... -> 188 (not 187.5 boundary).
        assert_eq!(quantize_intensity(127.5), 188);
    }

    #[test]
    fn quantize_planes_f32_matches_f64() {
        // The pipeline only ever stores LUT-domain values (EOTF outputs for
        // 8-bit inputs); cast them to f32 and compare the quantised keys
        // against the f64 evaluation. Rounding-boundary pixels may differ
        // by 1; everything else must agree.
        let lut = srgb_to_linear_lut();
        let w = 32usize;
        let h = 8usize;
        let bytes: Vec<u8> = (0..w * h).map(|i| ((i * 37) % 256) as u8).collect();
        let planes64: Vec<Vec<f64>> = (0..3)
            .map(|_| bytes.iter().map(|&b| lut[b as usize]).collect())
            .collect();
        let planes32: Vec<Vec<f32>> = planes64
            .iter()
            .map(|p| p.iter().map(|&v| v as f32).collect())
            .collect();
        let img64 = LinearImage {
            width: w,
            height: h,
            planes: planes64,
        };
        let img32 = LinearImage {
            width: w,
            height: h,
            planes: planes32,
        };
        let q64 = quantize_planes(&img64);
        let q32 = quantize_planes(&img32);
        for c in 0..3 {
            for i in 0..w * h {
                assert!(
                    (q64[c][i] as i32 - q32[c][i] as i32).unsigned_abs() <= 1,
                    "key drift beyond ±1 at channel {c} pixel {i}"
                );
            }
        }
    }

    #[test]
    fn search_keys_are_strictly_increasing() {
        // The branchless search relies on strictly increasing keys so the
        // "largest key <= v" step is well-defined; the EOTF is strictly
        // monotone and the cast through `T` preserves distinctness at these
        // magnitudes.
        for keys in [quantize_search_keys::<f64>(), quantize_search_keys::<f32>()] {
            for pair in keys.windows(2) {
                assert!(pair[0] < pair[1], "keys must be strictly increasing");
            }
        }
    }

    #[test]
    fn lut_member_round_trip_is_identity() {
        // Fast-path hits return quantize_intensity(key[b]); the round trip
        // drift is ~1e-12, far below the 0.5 rounding boundary, so it must
        // land back on b for every byte in both cast chains.
        for (b, &k) in quantize_search_keys::<f64>().iter().enumerate() {
            assert_eq!(quantize_intensity(k), b as u8, "f64 key round trip at {b}");
        }
        for (b, &k) in quantize_search_keys::<f32>().iter().enumerate() {
            assert_eq!(quantize_intensity(k), b as u8, "f32 key round trip at {b}");
        }
    }

    #[test]
    fn quantize_planes_matches_reference_for_mixed_values() {
        // LUT members (fast-path hits) interleaved with arbitrary values
        // (fallback path): below/above range, midpoints between members, one
        // ulp around each member, NaN and infinity. The fast path must equal
        // the reference evaluation element-wise for every input.
        let keys = quantize_search_keys::<f64>();
        let mut values: Vec<f64> = keys.to_vec();
        values.extend_from_slice(&[
            -1.0,
            -0.5,
            0.0,
            255.0,
            255.5,
            256.0,
            1000.0,
            f64::NAN,
            f64::INFINITY,
        ]);
        for i in 0..keys.len() - 1 {
            values.push((keys[i] + keys[i + 1]) / 2.0);
            values.push(f64::from_bits(keys[i].to_bits().wrapping_sub(1)));
            values.push(f64::from_bits(keys[i].to_bits().wrapping_add(1)));
        }
        values.reverse();

        let w = values.len();
        let img64 = LinearImage {
            width: w,
            height: 1,
            planes: vec![values.clone(), values.clone(), values.clone()],
        };
        let fast64 = quantize_planes(&img64);
        let reference64: Vec<u8> = values.iter().map(|&v| quantize_intensity(v)).collect();
        assert_eq!(
            fast64[0], reference64,
            "f64 fast path drifted from reference"
        );

        // Same guarantee through the f32 cast chain.
        let values32: Vec<f32> = values.iter().map(|&v| v as f32).collect();
        let img32 = LinearImage {
            width: values32.len(),
            height: 1,
            planes: vec![values32.clone(), values32.clone(), values32.clone()],
        };
        let fast32 = quantize_planes(&img32);
        let reference32: Vec<u8> = values32
            .iter()
            .map(|&v| quantize_intensity(v as f64))
            .collect();
        assert_eq!(
            fast32[0], reference32,
            "f32 fast path drifted from reference"
        );
    }

    #[test]
    fn icc_srgb_roundtrip_is_identity() {
        // An sRGB-tagged image converted sRGB -> sRGB is identity, which the
        // golden parity tests rely on.
        let srgb = lcms2::Profile::new_srgb();
        let icc = srgb.icc().expect("srgb profile serialization");
        let mut rgb = vec![0u8; 3 * 256];
        for i in 0..256usize {
            rgb[3 * i] = i as u8;
            rgb[3 * i + 1] = (255 - i) as u8;
            rgb[3 * i + 2] = ((i * 7) % 256) as u8;
        }
        let original = rgb.clone();
        icc_to_srgb(&icc, &mut rgb).expect("icc_to_srgb");
        icc_from_srgb(&icc, &mut rgb).expect("icc_from_srgb");
        let max_diff = rgb
            .iter()
            .zip(original.iter())
            .map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(max_diff <= 1, "sRGB round trip drifted by up to {max_diff}");
    }
}
