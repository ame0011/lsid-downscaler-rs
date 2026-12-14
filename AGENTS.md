# AGENTS.md

コミットメッセージはConventional Commitsに準拠し、1コミット = 1論理変更の単位で行う。

`CHANGELOG.md` は git-cliff(`cliff.toml`)による自動生成物なので手動編集しない。
リリース前に `git cliff --unreleased --tag vX.Y.Z -o CHANGELOG.md` を実行して更新する。
`feat`/`fix`/`perf`/`refactor`/`ci`/`revert` のコミットが changelog に載り、
`docs`/`chore`/`test`/`build`/`style` は除外される。単一のコミットを項目から外すには
コミットメッセージ末尾に `changelog: ignore` フッターを入れる。

このリポジトリは SHA-256 オブジェクト形式 (`extensions.objectformat = sha256`) を使うため、
libgit2 に SHA-256 サポートを有効化してビルドした git-cliff が必要
(`git2 = { features = ["unstable-sha256"] }` にパッチしたソースから `cargo install --force`)。
通常版の `cargo install git-cliff` では "unknown object format 'sha256'" で失敗する。
