//! End-to-end tests for the `lsid-downscaler-rs` command-line interface.
//!
//! These spawn the compiled binary (via `assert_cmd`) and check argument
//! parsing, exit codes, stderr/stdout messages, and the written output file.
//! A tiny generated image keeps each downscale fast; the testdata fixtures are
//! large and reserved for the ignored benchmark-style tests in the library.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

/// A small (64x64) RGB PNG with some colour variation, written into a fresh
/// temp directory. Returns the image path; the caller keeps the `TempDir`
/// guard alive so the directory outlives the CLI run.
fn make_input(dir: &TempDir) -> PathBuf {
    let path = dir.path().join("input.png");
    let mut img = image::RgbImage::new(64, 64);
    for (i, px) in img.pixels_mut().enumerate() {
        let v = (i as u32 as u8).wrapping_mul(3);
        *px = image::Rgb([v, v.wrapping_add(7), v.wrapping_add(13)]);
    }
    image::DynamicImage::ImageRgb8(img)
        .save(&path)
        .expect("write test input PNG");
    path
}

fn cmd() -> Command {
    Command::cargo_bin("lsid-downscaler-rs").expect("binary is built by cargo test")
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
        .stdout(predicate::str::contains("--scale"))
        .stdout(predicate::str::contains("--precision"));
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
