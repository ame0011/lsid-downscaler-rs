//! End-to-end tests for the `lsid-downscaler` command-line interface.
//!
//! These spawn the compiled binary (via `assert_cmd`) and check argument
//! parsing, exit codes, stderr/stdout messages, and the written output file.
//! A tiny generated image keeps each downscale fast; the testdata fixtures are
//! large and reserved for the ignored benchmark-style tests in the library.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use image::{ImageDecoder, ImageEncoder};
use predicates::prelude::*;
use tempfile::TempDir;

/// A `width` x `height` RGB PNG with some colour variation, written into a
/// fresh temp directory. Returns the image path; the caller keeps the
/// `TempDir` guard alive so the directory outlives the CLI run.
fn make_input_wh(dir: &TempDir, width: u32, height: u32) -> PathBuf {
    let path = dir.path().join("input.png");
    let mut img = image::RgbImage::new(width, height);
    for (i, px) in img.pixels_mut().enumerate() {
        let v = (i as u32 as u8).wrapping_mul(3);
        *px = image::Rgb([v, v.wrapping_add(7), v.wrapping_add(13)]);
    }
    image::DynamicImage::ImageRgb8(img)
        .save(&path)
        .expect("write test input PNG");
    path
}

/// A small (64x64) RGB PNG; see [`make_input_wh`].
fn make_input(dir: &TempDir) -> PathBuf {
    make_input_wh(dir, 64, 64)
}

/// The bytes of [`make_input`]'s image, for feeding the binary through a
/// pipe.
fn make_input_bytes() -> Vec<u8> {
    let dir = TempDir::new().unwrap();
    fs::read(make_input(&dir)).expect("read the generated test PNG")
}

/// A 64x64 PNG carrying the Little CMS sRGB profile as its embedded ICC
/// profile, as bytes.
fn make_icc_input_bytes() -> Vec<u8> {
    let icc = lcms2::Profile::new_srgb()
        .icc()
        .expect("sRGB profile serialization");
    let mut img = image::RgbImage::new(64, 64);
    for (i, px) in img.pixels_mut().enumerate() {
        let v = (i as u32 as u8).wrapping_mul(3);
        *px = image::Rgb([v, v.wrapping_add(7), v.wrapping_add(13)]);
    }
    let mut cursor = std::io::Cursor::new(Vec::new());
    let mut enc = image::codecs::png::PngEncoder::new(&mut cursor);
    enc.set_icc_profile(icc).expect("embed the sRGB profile");
    enc.write_image(img.as_raw(), 64, 64, image::ExtendedColorType::Rgb8)
        .expect("encode the test PNG");
    cursor.into_inner()
}

fn cmd() -> Command {
    Command::cargo_bin("lsid-downscaler").expect("binary is built by cargo test")
}

/// Read back a saved image's dimensions.
fn image_size(path: &Path) -> (u32, u32) {
    let img = image::open(path).expect("read output image");
    (img.width(), img.height())
}

#[test]
fn help_lists_usage() {
    cmd()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Usage:"))
        .stdout(predicate::str::contains("Arguments:"))
        .stdout(predicate::str::contains("Options:"))
        .stdout(predicate::str::contains("Image quality options:"))
        .stdout(predicate::str::contains("-r, --scale"))
        .stdout(predicate::str::contains("-s, --size"))
        .stdout(predicate::str::contains("-p, --precision"));
}

#[test]
fn version_prints() {
    cmd()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn missing_arguments_is_a_usage_error() {
    // No positional arguments at all -> clap usage error, exit code 2.
    cmd()
        .assert()
        .code(2)
        .stderr(predicate::str::contains("Usage:"));
}

#[test]
fn invalid_precision_is_a_usage_error() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("--precision")
        .arg("float")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("precision"));
}

#[test]
fn scale_must_be_greater_than_one() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("--scale")
        .arg("1")
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "scale must be a finite number greater than 1",
        ));
}

#[test]
fn default_target_is_scale_four() {
    // With neither --scale nor --size, the downscale factor defaults to 4.
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    cmd().arg(&input).arg(&output).assert().success();
    // 64 / 4 = 16.
    assert_eq!(image_size(&output), (16, 16));
}

#[test]
fn size_option_downscales_to_exact_size() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    // 32x8 from a 64x64 input: the aspect ratio differs, so each axis scales
    // by its own factor (2 and 8) and the output is exactly 32x8.
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("--size")
        .arg("32x8")
        .assert()
        .success();
    assert_eq!(image_size(&output), (32, 8));
}

#[test]
fn size_and_scale_together_is_a_usage_error() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("--size")
        .arg("16x16")
        .arg("--scale")
        .arg("4")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
    // The rejected run must not leave a file behind.
    assert!(!output.exists());
}

#[test]
fn malformed_size_values_are_usage_errors() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    for size in [
        "abc",
        "1920",
        "x",
        "0x16",
        "16x0",
        "-1x-1",
        "16.5x8",
        "16x8x4",
        "99999999999x8",
    ] {
        // `--size=<value>`: a bare `-1x-1` would be parsed as short flags.
        cmd()
            .arg(&input)
            .arg(&output)
            .arg(format!("--size={size}"))
            .assert()
            .code(2)
            .stderr(predicate::str::contains("invalid value"));
        // The rejected run must not leave a file behind.
        assert!(!output.exists());
    }
}

#[test]
fn size_not_smaller_than_input_is_an_error() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    // 64x64 input: a target that is equal or larger in either axis is not a
    // downscale target. (Zero dimensions never get here; `--size` rejects
    // them as malformed values.)
    for size in ["64x32", "32x64", "64x64", "128x32"] {
        cmd()
            .arg(&input)
            .arg(&output)
            .arg("--size")
            .arg(size)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("smaller than the input"));
        assert!(!output.exists());
    }
}

#[test]
fn size_matching_scale_gives_identical_output() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let by_scale = dir.path().join("by_scale.png");
    let by_size = dir.path().join("by_size.png");
    cmd()
        .arg(&input)
        .arg(&by_scale)
        .arg("--scale")
        .arg("4")
        .assert()
        .success();
    cmd()
        .arg(&input)
        .arg(&by_size)
        .arg("--size")
        .arg("16x16")
        .assert()
        .success();
    // 64 / 4 = 16 exactly, so the derived per-axis factors equal the scale
    // factor and the outputs must be byte-identical.
    assert_eq!(
        fs::read(&by_scale).expect("read --scale output"),
        fs::read(&by_size).expect("read --size output")
    );
}

#[test]
fn partial_size_preserves_aspect_ratio() {
    let dir = TempDir::new().unwrap();
    // A 64x32 (2:1) input: each partial form must hit the given axis and
    // derive the other proportionally (32 * 16 / 64 = 8), not stretch it.
    let input = make_input_wh(&dir, 64, 32);
    let by_width = dir.path().join("by_width.png");
    cmd()
        .arg(&input)
        .arg(&by_width)
        .arg("--size")
        .arg("16x")
        .assert()
        .success();
    assert_eq!(image_size(&by_width), (16, 8));
    let by_height = dir.path().join("by_height.png");
    cmd()
        .arg(&input)
        .arg(&by_height)
        .arg("--size")
        .arg("x8")
        .assert()
        .success();
    assert_eq!(image_size(&by_height), (16, 8));
}

#[test]
fn partial_size_matches_full_size() {
    let dir = TempDir::new().unwrap();
    // `-s 16x` on a 64x32 input derives height 8, so it must resolve to
    // exactly the same geometry as `-s 16x8` and produce byte-identical
    // output.
    let input = make_input_wh(&dir, 64, 32);
    let partial = dir.path().join("partial.png");
    let full = dir.path().join("full.png");
    cmd()
        .arg(&input)
        .arg(&partial)
        .arg("--size")
        .arg("16x")
        .assert()
        .success();
    cmd()
        .arg(&input)
        .arg(&full)
        .arg("--size")
        .arg("16x8")
        .assert()
        .success();
    assert_eq!(
        fs::read(&partial).expect("read partial --size output"),
        fs::read(&full).expect("read full --size output")
    );
}

#[test]
fn partial_size_not_smaller_than_input_is_an_error() {
    let dir = TempDir::new().unwrap();
    let input = make_input_wh(&dir, 64, 32);
    let output = dir.path().join("out.png");
    // The given axis must still be a downscale: `-s 64x` / `-s x32` keep it
    // (no downscale) and `-s 128x` / `-s x64` would upscale it.
    for size in ["64x", "128x", "x32", "x64"] {
        cmd()
            .arg(&input)
            .arg(&output)
            .arg("--size")
            .arg(size)
            .assert()
            .code(1)
            .stderr(predicate::str::contains("smaller than the input"));
        assert!(!output.exists());
    }
}

#[test]
fn alpha_must_be_finite() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    for alpha in ["NaN", "inf", "-inf"] {
        // `--alpha=<value>`: a bare `-inf` would be parsed as short flags.
        cmd()
            .arg(&input)
            .arg(&output)
            .arg(format!("--alpha={alpha}"))
            .assert()
            .code(1)
            .stderr(predicate::str::contains("alpha must be a finite number"));
        // The rejected run must not leave a file behind.
        assert!(!output.exists());
    }
}

#[test]
fn numeric_options_are_validated_before_decoding() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("out.png");
    // Undecodable stdin plus a bad numeric option: the option error must win
    // over the decode error, proving validation happens before the input is
    // read and decoded.
    for (arg, expected) in [
        ("--scale=NaN", "scale must be a finite number"),
        ("--alpha=NaN", "alpha must be a finite number"),
    ] {
        cmd()
            .arg("-")
            .arg(&output)
            .arg(arg)
            .write_stdin(b"not an image".as_slice())
            .assert()
            .code(1)
            .stderr(predicate::str::contains(expected));
        // The rejected run must not leave a file behind.
        assert!(!output.exists());
    }
}

#[test]
fn missing_output_directory_is_reported_before_decoding() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("no-such-dir").join("out.png");
    // Undecodable stdin plus a missing output directory: the directory error
    // must win over the decode error, proving the check happens before the
    // input is read and decoded.
    cmd()
        .arg("-")
        .arg(&output)
        .write_stdin(b"not an image".as_slice())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("output directory"));
    // The missing directory must not be created.
    assert!(!output.parent().unwrap().exists());
    // A real input with a missing output directory reports the same error.
    cmd()
        .arg(&input)
        .arg(&output)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no-such-dir"));
}

#[test]
fn missing_input_file_is_reported() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("out.png");
    cmd()
        .arg(dir.path().join("does-not-exist.png"))
        .arg(&output)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("failed to read"));
}

#[test]
fn unsupported_output_format_is_rejected() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.xyz");
    cmd()
        .arg(&input)
        .arg(&output)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("unsupported output format"));
    // The rejected format must not leave a file behind.
    assert!(!output.exists());
}

#[test]
fn input_equal_to_output_is_refused() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    cmd()
        .arg(&input)
        .arg(&input)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("same file"));
}

#[test]
fn existing_output_warns_and_overwrites() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    fs::write(&output, b"placeholder").expect("seed output file");
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("--scale")
        .arg("4")
        .assert()
        .success()
        .stderr(predicate::str::contains("already exists"));
    // 64 / 4 = 16.
    assert_eq!(image_size(&output), (16, 16));
}

#[test]
fn downscale_writes_expected_size() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("--scale")
        .arg("4")
        .assert()
        .success();
    // 64 / 4 = 16.
    assert_eq!(image_size(&output), (16, 16));
}

#[test]
fn short_flags_work_like_long_flags() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("-r")
        .arg("4")
        .arg("-a")
        .arg("5")
        .arg("-k")
        .arg("2")
        .arg("-p")
        .arg("f32")
        .assert()
        .success();
    // 64 / 4 = 16; `-k` only affects the weighting, not the output size.
    assert_eq!(image_size(&output), (16, 16));
}

#[test]
fn short_size_flag_works_like_long_flag() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("-s")
        .arg("32x8")
        .assert()
        .success();
    assert_eq!(image_size(&output), (32, 8));
}

#[test]
fn f32_precision_also_succeeds() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("--scale")
        .arg("4")
        .arg("--precision")
        .arg("f32")
        .assert()
        .success();
    assert_eq!(image_size(&output), (16, 16));
}

#[test]
fn timings_are_printed_to_stderr() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("--timings")
        .assert()
        .success()
        .stderr(predicate::str::contains("total"));
}

#[test]
fn stdin_input_writes_output_file() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("out.png");
    cmd()
        .arg("-")
        .arg(&output)
        .arg("--scale")
        .arg("4")
        .write_stdin(make_input_bytes())
        .assert()
        .success();
    // 64 / 4 = 16.
    assert_eq!(image_size(&output), (16, 16));
}

#[test]
fn stdout_output_is_a_decodable_png() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let out = cmd()
        .arg(&input)
        .arg("-")
        .arg("--scale")
        .arg("4")
        .output()
        .expect("run the binary");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    // PNG magic, then a decodable 16x16 image.
    assert!(
        out.stdout
            .starts_with(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n']),
        "stdout does not start with the PNG magic bytes"
    );
    let img = image::load_from_memory(&out.stdout).expect("decode the stdout PNG");
    assert_eq!((img.width(), img.height()), (16, 16));
}

#[test]
fn stdin_to_stdout_roundtrip() {
    let out = cmd()
        .arg("-")
        .arg("-")
        .arg("--scale")
        .arg("4")
        .write_stdin(make_input_bytes())
        .output()
        .expect("run the binary");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let img = image::load_from_memory(&out.stdout).expect("decode the stdout PNG");
    assert_eq!((img.width(), img.height()), (16, 16));
}

#[test]
fn format_flag_selects_jpeg_for_stdout() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let out = cmd()
        .arg(&input)
        .arg("-")
        .arg("--format")
        .arg("jpeg")
        .output()
        .expect("run the binary");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stdout.starts_with(&[0xFF, 0xD8, 0xFF]),
        "stdout does not start with the JPEG magic bytes"
    );
    let img = image::load_from_memory(&out.stdout).expect("decode the stdout JPEG");
    assert_eq!((img.width(), img.height()), (16, 16));
}

#[test]
fn format_flag_with_file_output_is_rejected() {
    let dir = TempDir::new().unwrap();
    let input = make_input(&dir);
    let output = dir.path().join("out.png");
    cmd()
        .arg(&input)
        .arg(&output)
        .arg("--format")
        .arg("png")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("--format"));
    // The rejected run must not leave a file behind.
    assert!(!output.exists());
}

#[test]
fn garbage_stdin_is_a_decode_error() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("out.png");
    cmd()
        .arg("-")
        .arg(&output)
        .write_stdin(b"this is not an image".as_slice())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("failed to decode image"));
    assert!(!output.exists());
}

#[test]
fn icc_profile_survives_a_pipe_roundtrip() {
    let icc = lcms2::Profile::new_srgb()
        .icc()
        .expect("sRGB profile serialization");
    let out = cmd()
        .arg("-")
        .arg("-")
        .arg("--scale")
        .arg("4")
        .write_stdin(make_icc_input_bytes())
        .output()
        .expect("run the binary");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut decoder = image::codecs::png::PngDecoder::new(std::io::Cursor::new(&out.stdout))
        .expect("decode the output PNG");
    // The original profile bytes are re-embedded verbatim.
    assert_eq!(
        decoder.icc_profile().expect("read the iCCP chunk"),
        Some(icc)
    );
}
