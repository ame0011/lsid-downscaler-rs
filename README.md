# lsid-downscaler-rs

画像の高性能なダウンスケーラーであるLSIDのRustによる高速実装です。
効率と実用性を重視しています。

## 🔰使い方

### コマンドライン

コマンドラインツールとしても使えます。

4分の1に縮小する:

```bash
lsid-downscaler-rs --scale 4 <INPUT> <OUTPUT>
```

`--k` の既定値は `--scale` の切り上げ (`ceil(scale)`) です。例: `--scale 4` → `k=4`、`--scale 2.5` → `k=3`。

リポジトリから `cargo run` で実行する:

```bash
cargo run -- --scale 4 <INPUT> <OUTPUT>
```

入出力可能な形式は[imageクレートの対応形式](https://docs.rs/image/latest/image/codecs/index.html#supported-formats)を参照してください。

### ⚖精度選択

既定で倍精度 (`f64`) で動作し[参照実装](https://github.com/ame0011/lsid-downscaler)と一致します。速度・省メモリ重視の場合は単精度 (`f32`) に切り替えられます:

```bash
lsid-downscaler-rs <INPUT> <OUTPUT> --precision f32
```

単精度モードでは使用メモリがほぼ半減しフィルタも少しだけ高速になりますが、丸め誤差により出力ピクセルが稀に ±1 変化することがあります(テスト画像では差分ピクセル0.006%程度)。

## ⏱️ベンチマーク

テストマシンのスペック:

| 項目 | 仕様 |
|------|------|
| OS | Microsoft Windows 11 Pro (64bit, Build 26300) |
| CPU | AMD Ryzen 7 7700 (8コア / 16スレッド) |
| メモリ | 64 GB (使用可能: 約63.7 GB) |

入力画像サイズ6016x4512、`--scale 4` `--k 3` `--alpha 5`  
[hyperfine](https://github.com/sharkdp/hyperfine) で計測

`hyperfine --warmup 3 --runs 5 --export-markdown R:/hyperfine.md 'target/release/lsid-downscaler-rs.exe testdata/largepicture.jpg R:\test.png'`

| Mean Wall Time [ms] | σ | min | max |
|---------------------|----|-----|-----|
| 605.2 ± 7.0 | 2.6 | 601.8 | 608.6 |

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
