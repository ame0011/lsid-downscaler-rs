# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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

## [0.1.0] - 2026-12-13

### Added
- Cargoで新規作成
- 依存クレートを追加 (image, clap, rayon, lcms2, thiserror)
- **error**: エラー型を追加
- **color**: SRGB変換・量子化・ICC変換
- **geometry**: スケールとウィンドウ配置の計算
- **cooccurrence**: 共起プロファイルの学習
- **data**: 中核データ型 (LinearImage, Options, Timings)
- **guide**: ガイド画像の生成
- **filter**: 共起誘導カーネルフィルタ
- **lsid**: パイプライン統合
- **io**: 画像の入出力 (ICC プロファイル対応)
- **cli**: コマンドラインインタフェース
- **cli**: --precision オプションで f32/f64 を切り替え可能に
- 出力ファイルが既に存在する場合に警告を追加
- 入力と出力が同一ファイルのときにエラーで終了
- --k 未指定時のデフォルトを ceil(scale) に変更
- **cli**: - による stdin/stdout パイプ入出力と --format を追加
- **cli**: 短縮オプション -s / -a / -k を追加
- **cli**: --precision の短縮表記 -p を追加

### Changed
- **color**: SRGB EOTF を 256 エントリ LUT として提供
- **cooccurrence**: 半平面オフセットの転置対称スキャンと u32 スクラッチ
- **lsid**: Quantize_planes を rayon で並列化
- **guide**: 内部サンプルの連続スライス高速経路
- **color**: Quantize_planes を color.rs へ移設
- **test**: ナイーブ実装と量子化ヘルパの重複を統合
- **io**: Load/save のピクセルループを並列化
- **data**: LinearImage/WeightLut を num-traits::Float でジェネリック化
- **release**: Fat LTO と codegen-units=1 を有効化して実行時間を約3%短縮
- **color**: Quantize_planes に LUT 逆引きファストパスを追加
- **cooccurrence**: Learn のチャンネル処理を並列化
- **io**: Load/save をデコード/エンコードの共通本体に分割
- フォーマットチェック・テスト・リリースビルドの GitHub Actions ワークフローを追加
- パッケージ名とバイナリ名を lsid-downscaler に変更
- **release**: タグと Cargo.toml のバージョン一致チェックとテスト実行を追加
- **release**: タグ時に crates.io へ publish するジョブを追加

### Fixed
- **alpha**: 非有限値の alpha を拒否するように
- **cli**: --scale/--alpha の検証をデコード前に行うように

[Unreleased]: <https://github.com/ame0011/lsid-downscaler-rs/compare/v0.1.0...HEAD>
[0.1.0]: <https://github.com/ame0011/lsid-downscaler-rs/releases/tag/v0.1.0>

