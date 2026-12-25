# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.0] - 2026-12-25

### Added
- Accept single-axis --size values that preserve the aspect ratio

### Changed
- Add clippy check to CI and the release gate
- Deny rustc and rustdoc warnings via [lints.rust]
- Move build-setup fragment out of .github/workflows
- Pin generated checkout action to v7
- Ensure clippy is installed in cross-build containers

### Fixed
- Fail fast when the output directory does not exist

[0.3.0]: <https://github.com/ame0011/lsid-downscaler-rs/compare/v0.2.0...v0.3.0>

