//! Image loading and saving.
//!
//! Loading decodes the file, converts an embedded ICC profile to sRGB (keeping
//! the original bytes for re-embedding), and linearises the pixels into the
//! 0-255 linear-light planes used by the pipeline (see [`crate::color`]).
//! Saving quantises the linear-light result back to 8-bit sRGB and, when the
//! target format can carry an ICC profile, re-embeds the original profile.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat};
use num_traits::{Float, NumCast};
use rayon::prelude::*;

use crate::color::{icc_from_srgb, icc_to_srgb, quantize_intensity, srgb_to_linear_lut};
use crate::data::LinearImage;
use crate::error::{Error, Result};

/// An image loaded from disk together with its embedded ICC profile, if any.
pub struct LoadedImage<T: Float> {
    /// Pixel data in linear light on the 0-255 scale, one plane per channel.
    pub image: LinearImage<T>,
    /// The embedded ICC profile, or `None` if the file had none (the data is
    /// then assumed to already be sRGB).
    pub original_icc: Option<Vec<u8>>,
}

/// Load an image from `path` into linear-light RGB planes.
///
/// The linearisation table is built in `f64` and cast into `T` once (256
/// entries), so for `T = f64` the stored values are bit-identical to the
/// previous implementation.
///
/// Any embedded ICC profile is converted to sRGB and retained in
/// [`LoadedImage::original_icc`] so [`save_image`] can re-embed it.
pub fn load_image<T: Float + Send + Sync>(path: &Path) -> Result<LoadedImage<T>> {
    let reader = image::ImageReader::open(path).map_err(|e| Error::Read {
        path: path.to_path_buf(),
        source: e,
    })?;
    let reader = reader.with_guessed_format().map_err(|e| Error::Read {
        path: path.to_path_buf(),
        source: e,
    })?;

    // The ICC profile is only reachable through the decoder, so decode via the
    // decoder explicitly instead of `ImageReader::decode` (which drops it).
    let mut decoder = reader.into_decoder()?;
    let icc = decoder.icc_profile()?;
    let img = DynamicImage::from_decoder(decoder)?;

    let width = img.width() as usize;
    let height = img.height() as usize;
    let mut rgb = img.to_rgb8().into_raw();

    let mut original_icc = None;
    if let Some(icc_bytes) = icc {
        match icc_to_srgb(&icc_bytes, &mut rgb) {
            Ok(()) => original_icc = Some(icc_bytes),
            Err(e) => eprintln!(
                "warning: could not convert the embedded profile to sRGB ({e}); assuming sRGB"
            ),
        }
    }

    let n = width * height;
    // Build the EOTF table in f64, then cast the 256 entries into `T` once;
    // the per-pixel work below is a plain table lookup.
    let lut = srgb_to_linear_lut();
    let lut: Vec<T> = lut
        .iter()
        .map(|&v| NumCast::from(v).expect("EOTF output is within f64 range"))
        .collect();
    // Each plane element is an independent table lookup, so channels and
    // pixels are processed in parallel; the result is bit-identical to the
    // serial loop.
    let planes: Vec<Vec<T>> = (0..3)
        .into_par_iter()
        .map(|c| {
            (0..n)
                .into_par_iter()
                .map(|i| lut[rgb[i * 3 + c] as usize])
                .collect()
        })
        .collect();

    Ok(LoadedImage {
        image: LinearImage {
            width,
            height,
            planes,
        },
        original_icc,
    })
}

/// Save a linear-light image to `path` as 8-bit sRGB.
///
/// When `original_icc` is present and the target format can carry an ICC
/// profile (PNG and TIFF in the `image` crate), the pixels are converted into
/// the original profile's space and the profile is re-embedded; otherwise the
/// image is saved as sRGB and a warning is printed.
pub fn save_image<T: Float + Send + Sync>(
    image: &LinearImage<T>,
    path: &Path,
    original_icc: Option<&[u8]>,
) -> Result<()> {
    let n = image.width * image.height;
    let mut rgb = vec![0u8; n * 3];
    // One chunk per pixel of the interleaved buffer; quantisation is
    // independent per pixel (evaluated in f64), so the buffer is filled in
    // parallel and the result is bit-identical to the serial loop.
    rgb.par_chunks_mut(3).enumerate().for_each(|(i, chunk)| {
        for c in 0..3 {
            chunk[c] =
                quantize_intensity(image.planes[c][i].to_f64().expect("float widens to f64"));
        }
    });

    let format = image::ImageFormat::from_path(path).map_err(|_| Error::UnsupportedFormat {
        path: path.to_path_buf(),
    })?;

    // Only PNG and TIFF implement ICC embedding in the `image` crate.
    let icc_supported = matches!(format, ImageFormat::Png | ImageFormat::Tiff);
    let mut icc_to_embed: Option<&[u8]> = None;
    if let Some(icc_bytes) = original_icc {
        if icc_supported {
            match icc_from_srgb(icc_bytes, &mut rgb) {
                Ok(()) => icc_to_embed = Some(icc_bytes),
                Err(e) => eprintln!(
                    "warning: could not convert back to the original profile ({e}); saving as sRGB"
                ),
            }
        } else {
            eprintln!("warning: the output format cannot embed an ICC profile; saving as sRGB");
        }
    }

    encode(
        path,
        format,
        image.width as u32,
        image.height as u32,
        &rgb,
        icc_to_embed,
    )
}

fn encode(
    path: &Path,
    format: ImageFormat,
    width: u32,
    height: u32,
    rgb: &[u8],
    icc: Option<&[u8]>,
) -> Result<()> {
    let color = ExtendedColorType::Rgb8;

    // Reject unsupported formats before creating (and truncating) the file.
    match format {
        ImageFormat::Png
        | ImageFormat::Jpeg
        | ImageFormat::WebP
        | ImageFormat::Tiff
        | ImageFormat::Bmp => {}
        _ => {
            return Err(Error::UnsupportedFormat {
                path: path.to_path_buf(),
            });
        }
    }

    let file = File::create(path).map_err(|e| Error::Write {
        path: path.to_path_buf(),
        source: e,
    })?;
    let mut writer = BufWriter::new(file);

    match format {
        ImageFormat::Png => {
            let mut enc = image::codecs::png::PngEncoder::new(writer);
            if let Some(icc) = icc {
                enc.set_icc_profile(icc.to_vec())
                    .map_err(|e| Error::Icc(e.to_string()))?;
            }
            enc.write_image(rgb, width, height, color)
                .map_err(Error::Encode)?;
        }
        ImageFormat::Tiff => {
            let mut enc = image::codecs::tiff::TiffEncoder::new(writer);
            if let Some(icc) = icc {
                enc.set_icc_profile(icc.to_vec())
                    .map_err(|e| Error::Icc(e.to_string()))?;
            }
            enc.write_image(rgb, width, height, color)
                .map_err(Error::Encode)?;
        }
        ImageFormat::Jpeg => {
            let enc = image::codecs::jpeg::JpegEncoder::new(writer);
            enc.write_image(rgb, width, height, color)
                .map_err(Error::Encode)?;
        }
        ImageFormat::WebP => {
            let enc = image::codecs::webp::WebPEncoder::new_lossless(writer);
            enc.write_image(rgb, width, height, color)
                .map_err(Error::Encode)?;
        }
        ImageFormat::Bmp => {
            let enc = image::codecs::bmp::BmpEncoder::new(&mut writer);
            enc.write_image(rgb, width, height, color)
                .map_err(Error::Encode)?;
        }
        _ => {
            return Err(Error::UnsupportedFormat {
                path: path.to_path_buf(),
            });
        }
    }

    Ok(())
}
