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

use rayon::prelude::*;
use std::time::Instant;

use crate::data::{LinearImage, Options, Timings};
use crate::error::Result;

/// Run the LSID pipeline on a linear-light image.
pub fn downscale(image: &LinearImage, options: &Options) -> Result<(LinearImage, Timings)> {
    let geom = crate::geometry::Geometry::new(image.width, image.height, options.scale)?;

    let t0 = Instant::now();
    let guide = crate::guide::generate(image, &geom);
    let t_guide = t0.elapsed();

    let t1 = Instant::now();
    let quantized = quantize_planes(image);
    let weights =
        crate::cooccurrence::learn(&quantized, image.width, image.height, options.k, options.alpha);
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

/// Quantize every plane of a linear-light image to 8-bit display intensities.
///
/// Each pixel is quantised independently, so the planes are processed in
/// parallel; the result is order-stable and bit-identical to the serial loop.
fn quantize_planes(image: &LinearImage) -> Vec<Vec<u8>> {
    image
        .planes
        .par_iter()
        .map(|plane| {
            plane
                .par_iter()
                .map(|&v| crate::color::quantize_intensity(v))
                .collect()
        })
        .collect()
}