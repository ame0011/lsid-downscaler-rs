# lsid-downscaler-rs

[English](README.md) | **日本語**

[![CI](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/ci.yml)
[![Release](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/release.yml/badge.svg)](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/release.yml)

画像の高性能なダウンスケーラーであるLSIDのRustによる高速実装です。
効率と実用性を重視しています。

## 🔰使い方

### コマンドライン

コマンドラインツールとしても使えます。

4分の1に縮小する:

```bash
lsid-downscaler --scale 4 <INPUT> <OUTPUT>
```

`--k` の既定値は `--scale` の切り上げ (`ceil(scale)`) です。例: `--scale 4` → `k=4`、`--scale 2.5` → `k=3`。

パイプからの入出力:

```bash
lsid-downscaler input.jpg - > out.png                           # パイプに出力
cat input.jpg | lsid-downscaler - out.png                       # パイプから入力
lsid-downscaler --format webp - - < input.jpg > out.webp        # 両方パイプ、WebP出力
```

`--format` で出力形式を選べます(既定は PNG)。

> [!WARNING]
> Windows では PowerShell の cmdlet(例: `cat`)を挟んだパイプや Windows PowerShell 5.1 経由でバイナリデータが壊れる可能性があります。PowerShell 7 以降のリダイレクト (`>`) と cmd.exe では正常に動作します。

リポジトリから `cargo run` で実行する:

```bash
cargo run -- --scale 4 <INPUT> <OUTPUT>
```

入出力可能な形式は[imageクレートの対応形式](https://docs.rs/image/latest/image/codecs/index.html#supported-formats)を参照してください。

ヒント: ImageMagickなどその他のツールと組み合わせることで非対応の形式でも入出力できるようになります。

```bash
magick input.heic png:- | lsid-downscaler --scale 4 - output.png
lsid-downscaler --scale 4 input.png - | cjxl --effort=8 --distance=2.0 - output.jxl
magick input.jxl png:- | lsid-downscaler --scale 4 - - | magick - output.jxl
```

### ⚖精度選択

既定で倍精度 (`f64`) で動作し[参照実装](https://github.com/ame0011/lsid-downscaler)と一致します。速度・省メモリ重視の場合は単精度 (`f32`) に切り替えられます:

```bash
lsid-downscaler <INPUT> <OUTPUT> --precision f32
lsid-downscaler <INPUT> <OUTPUT> -p f32
```

単精度モードでは使用メモリがほぼ半減しフィルタも少しだけ高速になりますが、丸め誤差により出力ピクセルが稀に ±1 変化することがあります(テスト画像では差分ピクセル0.006%程度)。

## ⏱️ベンチマーク

テストマシンのスペック:

| 項目 | 仕様 |
|------|------|
| OS | Microsoft Windows 11 Pro (64bit, Build 26300) |
| CPU | AMD Ryzen 7 7700 (8コア / 16スレッド) |
| メモリ | 64 GB (使用可能: 約63.7 GB) |

入力画像サイズ6016x4512、`--scale 4` `--k 4` `--alpha 5`  
[hyperfine](https://github.com/sharkdp/hyperfine) で計測

`hyperfine --warmup 3 --runs 5 'target/release/lsid-downscaler.exe --scale 4 --k 4 --alpha 5 testdata/largepicture.jpg -'`

| 精度 | Mean Wall Time [ms] |  σ  |  min  |  max  |
|------|---------------------|------|-------|-------|
| f64  | 650.9               | 2.1  | 648.1 | 653.4 |
| f32  | 628.4               | 12.3 | 618.9 | 649.0 |

### メモ

ビルド・性能の計測は上記テストマシンでの実測(hyperfine、構成間で交互ローテーション、
構成あたり n=20-48、`largepicture.jpg`、`--k 4`、その他既定)による。
条件が異なるため、絶対値を直接比較できない。
計測分散は ±20 ms クラスなので、それ未満の差は参考値。

- `[profile.release]`(Fat LTO + `codegen-units = 1`)でバイナリサイズを 10-14% 削減
  (3.86 MB → 3.21-3.31 MB、Windows CLI ビルド)
- Fat LTO + `codegen-units = 1` はパイプライン内計測(`--timings`、native ターゲット)で
  -5.3%(主因は co-occurrence 段)。wall 実測では効果 0-2.7% と大きく分散。Thin LTO のみは
  -0.9% と有意差なしのため不採用
- ~~ビルドターゲットに `x86-64-v3`(AVX2/FMA)を併用すると汎用ターゲット比でさらに
  -2.3-2.9%(両計測セッションで有意)。`target-cpu=native` との差はノイズ以内
  (AVX-512 の追加効果は本 workload でなし)。素の既定ビルド(汎用・LTOなし)比の
  総効果は約 2-5%~~
  - 全ターゲット×LTO 構成で出力画像がビット一致(SHA-256 検証) → f64 モードの参照
  実装一致に影響なし
  - 代償: release ビルド時間が増加する(sccache 有効時 25s → 58s、コールドキャッシュで約
  1.5x)
  - Cargo は依存クレート manifest の `[profile.release]` を無視するため、ライブラリ
  利用者のビルドは遅くならない(当リポジトリがルートのビルドのみ影響)
  - [quantizeファストパス導入の最適化](https://github.com/ame0011/lsid-downscaler-rs/commit/7090d4dc6c7e2a32f8ca2c035fb11e1065f7504c8f7ae0ce6431927e3de49a7b)により汎用ターゲットが最速に

## 🛠️開発

### コミットフック

未整形の Rust コードを拒否する pre-commit フックを同梱しています。  
クローン後、次のコマンドを1度だけ実行してください:

```bash
git config core.hooksPath .githooks
```

以後 `git commit` 時に `cargo fmt --check` が実行され、ステージ済みの Rust ファイルに未整形のコードがあるとコミットが拒否されます(Rust ファイルを含まないコミットではスキップされます)。

## クレジット

Suvrojit Mitra, G B Kevin Arjun, Sanjay Ghosh,  
["High-Quality and Large-Scale Image Downscaling for Modern Display Devices"](https://arxiv.org/abs/2510.24334),  
arXiv:2510.24334, 2025.

## ライセンス

[MIT license](LICENSE-MIT)または[Apache-2.0](LICENSE-APACHE)。
