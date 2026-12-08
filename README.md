# oss-apps

Rust製の小さなアプリとツールを、1つのリポジトリで保守するための置き場です。アプリは `apps/<名前>/` に並び、それぞれ独立して組み立て・試験・リリースします。

A home for small Rust apps and tools kept by the same maintainer. Each app lives in `apps/<name>/` and is built, tested and released on its own.

## アプリ

| アプリ | 何をするか | 状態 |
|---|---|---|
| [kintai](apps/kintai/)（勤怠） | 打刻のCSVから、日本の労働基準法にそって時間外・深夜・休日の時間を分けて計算する | 計算とCLI、月次の確認画面（参考値） |
| [kamoku](apps/kamoku/)（科目） | 日本の個人事業主が、自分のパソコンの中だけで帳簿をつける会計ソフト | 最初のアルファ版（作業中） |
| [model-reviewer](apps/model-reviewer/) | 受け取った3Dモデル（GLB・STL）を開いて確かめ、直して GLB で渡すデスクトップアプリ | 0.1.0 を公開済み |
| [meibo](apps/meibo/)（仮名） | 営業リストから新規開拓する個人や小チームのための CRM | 開発中の初期版 |

使い方と開発の手順は、各アプリの README にあります。コマンドは、アプリのフォルダへ移ってから実行します。変更を出すときは、先に [CONTRIBUTING.md](CONTRIBUTING.md) を読んでください。

## 元のリポジトリ

2026年12月に、4つのリポジトリをここへまとめました。元のリポジトリは消さず、読み取り専用で残しています。それまでの PR の記録と、model-reviewer 0.1.0 の配布物は、元の場所にあります。

- [haranishi/kintai](https://github.com/haranishi/kintai)
- [haranishi/kamoku](https://github.com/haranishi/kamoku)
- [haranishi/model-reviewer](https://github.com/haranishi/model-reviewer)
- [haranishi/meibo](https://github.com/haranishi/meibo)

コミットの履歴は引き継いでいます。コミットの ID は変わったので、元の ID との対応を `.kiro/specs/monorepo-migration/commit-map/` に置いています。

## ライセンス

アプリごとに、そのフォルダの中のライセンス表記に従います。最上位のファイルは MIT または Apache-2.0 のどちらかを選べます（[LICENSE-MIT](LICENSE-MIT)・[LICENSE-APACHE](LICENSE-APACHE)）。
