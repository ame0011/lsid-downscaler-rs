# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-14

### Added
- **lib**: 軸ごとの縮小倍率と解像度指定ターゲット (Target::Size) を追加
- **cli**: 解像度指定オプション --size を追加
- **cli**: [**BREAKING**] Swap -s to --size and give --scale the -r short flag
- **cli**: Group quality options under a dedicated help heading

### Changed
- **release**: Cargo-dist を導入しリリースワークフローを生成
- **release**: Crates.io publish を dist のカスタムジョブとして維持
- **release**: ビルド前に cargo test を実行してリリースをゲート
- **release**: Unix のアーカイブを .tar.zst で配布する

[0.2.0]: <https://github.com/ame0011/lsid-downscaler-rs/compare/v0.1.0...v0.2.0>

