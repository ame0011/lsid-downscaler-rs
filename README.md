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

### 精度選択

パイプラインは既定で倍精度 (`f64`) で動作し、参照実装 (NumPy) と一致します。速度・メモリ重視の場合は単精度 (`f32`) に切り替えられます:

```bash
lsid-downscaler-rs <INPUT> <OUTPUT> --precision f32
```

単精度モードでは使用メモリがほぼ半減しフィルタも高速になりますが、丸め誤差により出力ピクセルが稀に ±1 変化することがあります(テスト画像では差分ピクセル0.006%程度)。

## ベンチマーク

(ここに書く)

## クレジット

Suvrojit Mitra, G B Kevin Arjun, Sanjay Ghosh,  
["High-Quality and Large-Scale Image Downscaling for Modern Display Devices"](https://arxiv.org/abs/2510.24334),  
arXiv:2510.24334, 2025.

## ライセンス

[MIT license](LICENSE-MIT)または[Apache-2.0](LICENSE-APACHE)。
