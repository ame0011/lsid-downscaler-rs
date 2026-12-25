# lsid-downscaler-rs

[![CI](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/ci.yml)
[![Release](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/release.yml/badge.svg)](https://github.com/ame0011/lsid-downscaler-rs/actions/workflows/release.yml)
[![Semantic Versioning 2.0.0](https://img.shields.io/badge/semver-2.0.0-%23FE5196?style=flat&labelColor=%23343b43)](https://semver.org/spec/v2.0.0.html)
[![Conventional Commits](https://img.shields.io/badge/Conventional%20Commits-1.0.0-%23FE5196?logo=conventionalcommits&logoColor=white&labelColor=%23343b43)](https://conventionalcommits.org)
![Crates.io Version](https://img.shields.io/crates/v/lsid-downscaler?labelColor=%23343b43)
![Crates.io MSRV](https://img.shields.io/crates/msrv/lsid-downscaler?labelColor=%23343b43)
![Crates.io Size (version)](https://img.shields.io/crates/size/lsid-downscaler/0.2.0?labelColor=%23343b43)
![Crates.io Downloads (latest version)](https://img.shields.io/crates/dv/lsid-downscaler?labelColor=%23343b43)

[English](README.md) | **日本語**

画像の高品質なダウンスケーラーであるLSIDのRustによる高速実装です。
効率と実用性を重視しています。

## 🔰使い方

### コマンドライン

コマンドラインツールとしても使えます。

4分の1に縮小する:

```bash
lsid-downscaler --scale 4 input.png output.png
lsid-downscaler -r 4 input.png output.png
```

`--k` の既定値は `--scale` の切り上げ (`ceil(scale)`) です。例: `--scale 4` → `k=4`、`--scale 2.5` → `k=3`。

画素数を指定して縮小する:

```bash
lsid-downscaler --size 1920x1080 input.png output.png
lsid-downscaler -s 1920x1080 input.png output.png
lsid-downscaler -s 1920x input.png output.png
lsid-downscaler -s x1080 input.png output.png
```

`--size` と `--scale` はどちらか一方のみ使えます。  
(どちらも指定しない場合は既定値の `--scale 4` になります。)

アスペクト比が元画像と異なる場合は引き伸ばしになります(64x64 の入力に `--size 32x8` を指定すると 32x8 の出力)。  
片側だけの指定(ImageMagick スタイル)はアスペクト比を維持します: `--size 1280x` は横幅を 1280 ピクセルに縮小し、縦幅をアスペクト比を保って比例的に導出します(`--size x720` は縦幅を 720 ピクセルに縮小して横幅を導出)。  
自動設定される `--k` の値は縦か横の倍率の最大値の切り上げになります。

その他の品質オプション:

- `--alpha`(既定 `5`): co-occurrence の重み付けの強さ。大きいほど正規化された co-occurrence が重みを支配し、`0` に近いと box average に近くなります。負値を指定すると重み付けが反転し、よくある色ではなく珍しい色が強調されるため、`1` 以上を推奨します。
- `--k`: 自動設定される近傍サイズを上書きします(論文では `k >= scale` を推奨)。
- `--timings`: 段階別の計測時刻を stderr に出力します。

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
  - [quantizeファストパス導入の最適化](https://github.com/ame0011/lsid-downscaler-rs/commit/7090d4d)により汎用ターゲットが最速に

## 🛠️開発

### コミットフック

未整形の Rust コードを拒否する pre-commit フックを同梱しています。  
クローン後、次のコマンドを1度だけ実行してください:

```bash
git config core.hooksPath .githooks
```

以後 `git commit` 時に `cargo fmt --check` が実行され、ステージ済みの Rust ファイルに未整形のコードがあるとコミットが拒否されます(Rust ファイルを含まないコミットではスキップされます)。

### 依存関係チェック

依存関係ポリシーは [cargo-deny](https://embarkstudios.github.io/cargo-deny/)(設定: [`deny.toml`](deny.toml))で強制する。RustSec のセキュリティ勧告、厳格なライセンス許可リスト(copyleft ライセンスは不可)、ワイルドカード版指定の禁止、crates.io のみからの依存取得をチェックする。チェック対象のグラフは配布している 8 ターゲットに限定している。CI では push と pull request のたびに `cargo deny check` を実行する。

ローカルで実行する場合:

```bash
cargo install cargo-deny  # or: cargo binstall cargo-deny
cargo deny check
```

### ブランチ保護

`main` は保護ブランチであり、**すべての CI チェック**(フォーマット、clippy、テスト、cargo-deny の依存ポリシー)を required status check として指定している。これは共同作業者による pull request のマージと push をゲートする対象だが、リポジトリ管理者には免除が適用されるため、保守者が `main` へ直接 push する通常のワークフローは変わらない。pull request(Dependabot など)にとっては、マージ前に満たすべき可視的な品質基準として機能する。設定はリポジトリ設定(Settings → Branches)側にあり、バージョン管理されないため、`ci.yml` のジョブ名やテストマトリクスを変更する場合は規則側も合わせて更新すること(さもないと pull request がブロックされ続ける)。

### リリース手順

[`v*` タグの push](.github/workflows/release.yml) により自動化されている。

**前提**: リリース対象の変更がすべて `main` にマージ済みであること。また、crates.io への publish に使う `CARGO_REGISTRY_TOKEN`(publish 権限付き API トークン)がリポジトリの secrets に設定済みであること。

1. **品質チェック** — 以下がすべて通ることを確認する(lint ポリシーは `Cargo.toml` の `[lints.rust]` / `[lints.clippy]` に集約してあるため、素の `cargo clippy` ですでに警告時に落ちる):

   ```bash
   cargo fmt --all -- --check
   cargo clippy --all-targets --locked
   cargo test --locked
   ```

2. **CHANGELOG 生成** — [git-cliff](https://git-cliff.org/)(設定は `cliff.toml`)でコミット履歴から `CHANGELOG.md` を再生成する。`--unreleased --tag` を付けると、前回タグ以降のコミットを今回のリリース版名で描画できる:

   ```bash
   git cliff --unreleased --tag v0.2.1 -o CHANGELOG.md
   ```

   生成結果をコミットする(例: `docs: update CHANGELOG.md for v0.2.1`)。コミットメッセージは Conventional Commits 規約に従うこと(`feat`/`fix`/`perf`/`refactor`/`ci`/`revert` が changelog の項目となり、`docs`/`chore`/`test`/`build`/`style` は除外される)。あるコミットを項目から外したい場合は、メッセージ末尾に `changelog: ignore` フッターを入れる。

3. **バージョン更新** — `Cargo.toml` の `version` を次のリリース版(例 `0.2.1`)に更新する。あわせて両 README の Crates.io Size バッジの URL のバージョンも更新する(このバッジはバージョンの明示指定が必要なため、リリースに自動追従しない)。`Cargo.lock` は `cargo check` などを実行すると新しいバージョンに同期されるので、すべてコミットして `main` へ push する。

4. **タグの作成と push** — `Cargo.toml` のバージョンと一致する注釈付きタグを打って push する。タグとバージョンが一致しない場合はリリースは中断される:

   ```bash
   git tag -a v0.2.1 -m "v0.2.1"
   git push origin v0.2.1
   ```

5. **リリース確認** — タグの push により Release ワークフローが起動する。GitHub の Actions タブで完了を見届け、[crates.io](https://crates.io/crates/lsid-downscaler) と GitHub Release の両方が更新されたことを確認する。

ワークフローは [cargo-dist](https://axodotdev.github.io/cargo-dist/) が生成する(設定: [`dist-workspace.toml`](dist-workspace.toml))。`plan` → `build-local-artifacts`(まず clippy とテスト、次に 8 ターゲットのバイナリビルド。Unix の成果物は cargo-binstall が自動検出する `.tar.zst` アーカイブ)→ `build-global-artifacts`(チェックサムとマニフェスト)→ `host`(GitHub Release の作成と成果物の添付)→ `publish`([`.github/workflows/publish-crates-io.yml`](.github/workflows/publish-crates-io.yml)、crates.io へ publish)の順で進行する。publish は GitHub Release の作成に成功した後にのみ実行されるため、不良ビルドが crates.io に届くことはない。

> [!IMPORTANT]
> crates.io への publish は**不可逆**です(同じバージョンの再 publish・削除はできない)。タグを push する前に、バージョン番号とリリース内容をよく確認してください。publish が失敗した場合、crates.io には何も反映されません(安全側)。

## クレジット

Suvrojit Mitra, G B Kevin Arjun, Sanjay Ghosh,  
["High-Quality and Large-Scale Image Downscaling for Modern Display Devices"](https://arxiv.org/abs/2510.24334),  
arXiv:2510.24334, 2025.

## ライセンス

[MITライセンス](LICENSE-MIT)または[Apache License, Version 2.0](LICENSE-APACHE)のいずれかのライセンスに基づいて使用できます。
