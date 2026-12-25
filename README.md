# lsid-downscaler-rs

[![CI](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/ci.yml)
[![Release](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/release.yml/badge.svg)](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/release.yml)
[![Semantic Versioning 2.0.0](https://img.shields.io/badge/semver-2.0.0-%23FE5196?style=flat&labelColor=%23343b43)](https://semver.org/spec/v2.0.0.html)
[![Conventional Commits](https://img.shields.io/badge/Conventional%20Commits-1.0.0-%23FE5196?logo=conventionalcommits&logoColor=white&labelColor=%23343b43)](https://conventionalcommits.org)
![Crates.io Version](https://img.shields.io/crates/v/lsid-downscaler?labelColor=%23343b43)
![Crates.io MSRV](https://img.shields.io/crates/msrv/lsid-downscaler?labelColor=%23343b43)
![Crates.io Size (version)](https://img.shields.io/crates/size/lsid-downscaler/0.3.0?labelColor=%23343b43)
![Crates.io Downloads (latest version)](https://img.shields.io/crates/dv/lsid-downscaler?labelColor=%23343b43)

**English** | [日本語](README.ja.md)

A fast Rust implementation of LSID, a high-quality image downscaler. It emphasizes efficiency and practicality.

## 🔰 Usage

### Command line

It can also be used as a command-line tool.

Downscale to one quarter:

```bash
lsid-downscaler --scale 4 input.png output.png
lsid-downscaler -r 4 input.png output.png
```

The default for `--k` is the ceiling of `--scale` (`ceil(scale)`). Example: `--scale 4` → `k=4`, `--scale 2.5` → `k=3`.

Resize by specifying the pixel dimensions:

```bash
lsid-downscaler --size 1920x1080 input.png output.png
lsid-downscaler -s 1920x1080 input.png output.png
lsid-downscaler -s 1920x input.png output.png
lsid-downscaler -s x1080 input.png output.png
```

`--size` cannot be used together with `--scale`.
If neither is specified, the default `--scale 4` is used.

If the aspect ratio differs from that of the original image, the image will be stretched (for example, specifying `--size 32x8` for a 64x64 input produces a 32x8 output).
Omitting one dimension keeps the aspect ratio instead (ImageMagick style): `--size 1280x` scales the width to 1280 pixels and derives the height proportionally, and `--size x720` scales the height to 720 pixels and derives the width.
The automatically set value for `--k` is the ceiling of the larger of the vertical and horizontal scale factors.

Further quality options:

- `--alpha` (default `5`): strength of the co-occurrence weighting. Larger values make the normalized co-occurrence dominate the weight; near `0` the result approaches a box average. Negative values invert the weighting (rare colours are emphasized instead of common ones), so at least `1` is recommended.
- `--k`: overrides the automatically set neighborhood size (the paper recommends `k >= scale`).
- `--timings`: prints per-stage timings to stderr.

Input/output via pipes:

```bash
lsid-downscaler input.jpg - > out.png                           # write to a pipe
cat input.jpg | lsid-downscaler - out.png                       # read from a pipe
lsid-downscaler --format webp - - < input.jpg > out.webp        # both pipes, WebP output
```

You can choose the output format with `--format` (the default is PNG).

> [!WARNING]
> On Windows, binary data can be corrupted when piping through PowerShell cmdlets (e.g. `cat`) or via Windows PowerShell 5.1. Binary piping works correctly with redirection (`>`) in PowerShell 7 or later, and with cmd.exe.

Run from the repository with `cargo run`:

```bash
cargo run -- --scale 4 <INPUT> <OUTPUT>
```

For the supported input/output formats, see the [image crate's supported formats](https://docs.rs/image/latest/image/codecs/index.html#supported-formats).

Tip: by combining it with other tools such as ImageMagick, you can also handle formats that are not directly supported.

```bash
magick input.heic png:- | lsid-downscaler --scale 4 - output.png
lsid-downscaler --scale 4 input.png - | cjxl --effort=8 --distance=2.0 - output.jxl
magick input.jxl png:- | lsid-downscaler --scale 4 - - | magick - output.jxl
```

### ⚖ Precision selection

By default it runs in double precision (`f64`), matching the [reference implementation](https://github.com/ame0011/lsid-downscaler). For speed and memory efficiency you can switch to single precision (`f32`):

```bash
lsid-downscaler <INPUT> <OUTPUT> --precision f32
lsid-downscaler <INPUT> <OUTPUT> -p f32
```

In single-precision mode, memory usage is roughly halved and the filter is slightly faster, but rounding errors may cause output pixels to differ by ±1 occasionally (about 0.006% of pixels differ on the test image).

## ⏱️ Benchmarks

Test machine specifications:

| Item | Specification |
|------|------|
| OS | Microsoft Windows 11 Pro (64bit, Build 26300) |
| CPU | AMD Ryzen 7 7700 (8 cores / 16 threads) |
| Memory | 64 GB (usable: ~63.7 GB) |

Input image size 6016x4512, `--scale 4` `--k 4` `--alpha 5`  
measured with [hyperfine](https://github.com/sharkdp/hyperfine)

`hyperfine --warmup 3 --runs 5 'target/release/lsid-downscaler.exe --scale 4 --k 4 --alpha 5 testdata/largepicture.jpg -'`

| Precision | Mean Wall Time [ms] |  σ  |  min  |  max  |
|------|---------------------|------|-------|-------|
| f64  | 650.9               | 2.1  | 648.1 | 653.4 |
| f32  | 628.4               | 12.3 | 618.9 | 649.0 |

### Notes

Build and performance measurements are based on actual runs on the test machine above (hyperfine, alternating rotation between configurations, n=20-48 per configuration, `largepicture.jpg`, `--k 4`, other defaults).
Because the conditions differ, the absolute values cannot be compared directly.
The measurement variance is on the order of ±20 ms, so differences smaller than that are indicative only.

- `[profile.release]` (Fat LTO + `codegen-units = 1`) reduces the binary size by 10-14%
  (3.86 MB → 3.21-3.31 MB, Windows CLI build)
- Fat LTO + `codegen-units = 1` gives -5.3% in in-pipeline measurement (`--timings`, native
  target), mainly from the co-occurrence stage. In wall-clock measurements the effect varies
  widely (0-2.7%). Thin LTO alone was -0.9% with no significant difference, so it was not adopted
- ~~Adding `x86-64-v3` (AVX2/FMA) to the build target gives a further -2.3-2.9% over the generic
  target (significant in both measurement sessions). The difference from `target-cpu=native` is
  within noise (no additional AVX-512 effect for this workload). The total effect over the plain
  default build (generic, no LTO) is about 2-5%~~
  - Output images are bit-identical across all target×LTO configurations (SHA-256 verified) → no
    impact on f64-mode reference-implementation parity
  - Trade-off: release build time increases (25s → 58s with sccache, ~1.5x with a cold cache)
  - Cargo ignores `[profile.release]` in dependency crate manifests, so library users' builds do
    not slow down (only this repository's root build is affected)
  - The generic target became the fastest thanks to the [quantize fast-path optimization](https://github.com/ame0011/lsid-downscaler-rs/commit/7090d4d)

## 🛠️ Development

### Commit hooks

A pre-commit hook that rejects unformatted Rust code is included.  
After cloning, run the following command once:

```bash
git config core.hooksPath .githooks
```

From then on, `cargo fmt --check` runs on `git commit`, and the commit is rejected if any staged Rust file contains unformatted code (it is skipped for commits that contain no Rust files).

### Dependency checks

The dependency policy is enforced with [cargo-deny](https://embarkstudios.github.io/cargo-deny/) (configuration: [`deny.toml`](deny.toml)): RustSec security advisories, a strict license allowlist (copyleft licenses are not accepted), no wildcard version requirements, and crates.io-only dependency sources. The checked graph is limited to the eight shipped targets. CI runs `cargo deny check` on every push and pull request.

To run it locally:

```bash
cargo install cargo-deny  # or: cargo binstall cargo-deny
cargo deny check
```

### Branch protection

`main` is a protected branch with **all CI checks** (format, clippy, tests, and the cargo-deny dependency policy) configured as required status checks. These gate pull-request merges and direct pushes for collaborators; repository admins are exempt, so direct pushes to `main` by the maintainer keep working, and for pull requests (e.g. Dependabot's) the checks serve as the visible quality bar to satisfy before merging. The configuration lives in the repository settings (Settings → Branches) rather than in version control — renaming CI jobs or changing the test matrix in `ci.yml` requires updating the rule to match, or pull requests stay blocked.

### Release process

This is automated by [pushing a `v*` tag](.github/workflows/release.yml).

**Prerequisites**: all changes intended for the release are merged into `main`, and the `CARGO_REGISTRY_TOKEN` secret (an API token with publish permission) is configured in the repository for publishing to crates.io.

1. **Quality checks** — make sure all of the following pass (the lint policy lives in `Cargo.toml` under `[lints.rust]` / `[lints.clippy]`, so a plain `cargo clippy` already fails on any warning):

   ```bash
   cargo fmt --all -- --check
   cargo clippy --all-targets --locked
   cargo test --locked
   ```

2. **Generate the changelog** — regenerate `CHANGELOG.md` from the commit history with [git-cliff](https://git-cliff.org/) (configured in `cliff.toml`). `--unreleased --tag` renders the commits since the previous tag under the version about to be released:

   ```bash
   git cliff --unreleased --tag v0.2.1 -o CHANGELOG.md
   ```

   Commit the result (e.g. `docs: update CHANGELOG.md for v0.2.1`). Keep commit messages conventional: `feat`/`fix`/`perf`/`refactor`/`ci`/`revert` become changelog entries, while `docs`/`chore`/`test`/`build`/`style` are skipped. A commit can be excluded from the changelog with a trailing `changelog: ignore` footer.

3. **Bump the version** — update `version` in `Cargo.toml` to the next release (e.g. `0.2.1`). Also update the pinned version in the Crates.io Size badge URL in both READMEs (that badge requires an explicit version, so it does not track releases automatically). `Cargo.lock` is synced to the new version when you run `cargo check` or similar, so commit everything and push to `main`.

4. **Create and push the tag** — create an annotated tag matching the `Cargo.toml` version and push it. If the tag and version do not match, the release is aborted:

   ```bash
   git tag -a v0.2.1 -m "v0.2.1"
   git push origin v0.2.1
   ```

5. **Verify the release** — pushing the tag starts the Release workflow. Watch it complete in the GitHub Actions tab, then confirm that both [crates.io](https://crates.io/crates/lsid-downscaler) and the GitHub Release have been updated.

The workflow is generated by [cargo-dist](https://axodotdev.github.io/cargo-dist/) (configuration: [`dist-workspace.toml`](dist-workspace.toml)). It runs `plan` → `build-local-artifacts` (clippy and tests first, then the binaries for the 8 targets; Unix artifacts are `.tar.zst` archives, which cargo-binstall auto-detects) → `build-global-artifacts` (checksums and manifest) → `host` (creates the GitHub Release with the artifacts attached) → `publish` ([`.github/workflows/publish-crates-io.yml`](.github/workflows/publish-crates-io.yml), to crates.io). The publish step runs only after the GitHub Release is up, so a broken build never reaches crates.io.

> [!IMPORTANT]
> Publishing to crates.io is **irreversible** (you cannot re-publish or delete a version). Double-check the version number and release contents before pushing the tag. If the publish fails, nothing is reflected on crates.io (fail-safe).

## Credits

Suvrojit Mitra, G B Kevin Arjun, Sanjay Ghosh,  
["High-Quality and Large-Scale Image Downscaling for Modern Display Devices"](https://arxiv.org/abs/2510.24334),  
arXiv:2510.24334, 2025.

## License

Licensed under either the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
