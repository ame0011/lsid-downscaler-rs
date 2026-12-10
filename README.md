# lsid-downscaler-rs

画像の高性能なダウンスケーラーであるLSIDのRustによる高速実装です。
効率と実用性を重視しています。

## 🔰使い方

### コマンドライン

コマンドラインツールとしても使えます。

```bash
lsid-downscaler-rs <INPUT> <OUTPUT>
```

リポジトリから `cargo run` で実行する:

```bash
cargo run <INPUT> <OUTPUT>
```

入出力可能な形式は[imageクレートの対応形式](https://docs.rs/image/latest/image/codecs/index.html#supported-formats)を参照してください。

## クレジット

Suvrojit Mitra, G B Kevin Arjun, Sanjay Ghosh,  
["High-Quality and Large-Scale Image Downscaling for Modern Display Devices"](https://arxiv.org/abs/2510.24334),  
arXiv:2510.24334, 2025.

## ライセンス

[MIT license](LICENSE-MIT)または[Apache-2.0](LICENSE-APACHE)。
