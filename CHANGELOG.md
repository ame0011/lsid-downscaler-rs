# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Unix prebuilt archives are now distributed as `.tar.zst` instead of
  `.tar.gz`. Extract with `tar --zstd -xf` (or `bsdtar` / 7-Zip); they
  remain installable via `cargo binstall lsid-downscaler`.

## [0.1.0] - 2026-12-13

### Added

- Initial release of `lsid-downscaler`: a fast Rust implementation of LSID,
  a high-quality image downscaler based on co-occurrence-guided kernel filtering.
- CLI with `--scale`/`-r` (scale factor), `--size`/`-s` (pixel dimensions),
  `--k` (kernel size), `--format` (output format), and pipe I/O support.
- Color management via Little CMS (ICC profile conversion).
- Prebuilt binaries for Windows (x64 / x86 / ARM64), Linux (x64 / x86 / ARM64),
  and macOS (x64 / ARM64) on GitHub Releases, and the crate on crates.io.

[Unreleased]: https://github.com/ame0011/lsid-downscaler-rs/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/ame0011/lsid-downscaler-rs/releases/tag/v0.1.0