# 検証の記録：4つのリポジトリを1つにまとめる

2026-12-08 に実施した。取り込みは PR #1〜#4、共通の検査の直しは PR #5、仕上げは PR #6。設定と切り替えは、その後に行った。

## 取り込んだ中身は、元の main と同じ

| アプリ | 元の main | 元のコミット数 | 取り込みのマージ | `apps/<名前>` の tree |
|---|---|---|---|---|
| kintai | `70b1fa08e8ee` | 13 | `564ef521ee81` | `2e0f1ee20939` |
| kamoku | `68941206547e` | 54 | `3d3ec3f8888d` | `c7af7e8cc33f` |
| model-reviewer | `68e2fed54d04` | 199 | `b6a96eb04f0a` | `fd40a14cb983` |
| meibo | `9cdeae16e07f` | 108 | `346e28da2520` | `58ac216bd99b` |

元のリポジトリを GitHub から取り直して `git rev-parse 'main^{tree}'` を計算し、このリポジトリの `git rev-parse <取り込みのマージ>:apps/<名前>` と比べた。4つとも一致した。書き直した後のコミット数も元と同じで、対応表（`commit-map/`）の行数と合う。取り込みのマージより後のコミットは、置き場所に合わせた直しと、下の「途中で見つけて直したもの」である。

## 履歴の書き直し

GitHub から取り直した複製の上で、アプリごとに1回だけ実行した。

```sh
git filter-repo --to-subdirectory-filter apps/<名前> --tag-rename '':'<名前>-' \
  --mailmap <保守者の個人のアドレスを、GitHub の匿名アドレスへ対応づけるファイル> \
  --message-callback "
message = re.sub(br'(?<![\w/])#(\d+)\b', br'haranishi/<名前>#\1', message)
return message.replace(<個人のアドレス>, <匿名アドレス>)"
```

- main の全履歴に、個人のアドレスは残っていない（作者・コミッター・本文・ファイルを検索して0件）。
- 取り込んだ履歴のコミット文に、番号だけの `#12` は残っていない（0件）。元のリポジトリを指す形は、合わせて54か所ある。
- 2回実行して、同じコミットの ID になることを model-reviewer で確かめた。
- タグは `model-reviewer-v0.1.0` だけを引き継いだ。指すコミットは、対応表で元の `v0.1.0` と対になる。Release は作っていない。

## 秘密情報の走査

gitleaks 8.30.1 の既定の規則で、main の全履歴（408コミット）を走査した。検出は、meibo の試験が使う作り物の `submission_key` の1件だけで、`.gitleaksignore` に書いてある。

新しい走査のやり方（PR #5）は、使い捨てのリポジトリで確かめた。マージで入った側（2つ目の親）にある作り物の鍵を見つけて失敗し、HEAD からたどれない別のブランチの鍵では失敗しない。

## 検査の結果

PR #1〜#5 は、マージの時点で検査がすべて成功している。

- kintai（#1）：3つの OS の試験、最小の Rust、依存、REUSE、文書、差分試験、画面の実操作、守りを外す試験
- kamoku（#2）：2つの OS の試験、最小の Rust、依存、REUSE、文書、Rust UI の生成、ブラウザのお試し版、本物のサーバーでの通し試験
- model-reviewer（#3）：3つの OS の clippy と試験、最小の Rust、整形とライセンス、3つの OS 向けの配布物の組み立てと起動の試し
- meibo（#4）：quality・cloud・browser・worker・msrv、公開デモの demo

手元では、置き場所の前提を直した所を、それぞれの試験で確かめた。

- kintai：`cargo test --workspace --locked`、`cargo xtask check-links`、`check-spec-trace --strict`、`cargo xtask mutate tools/mutations/harness-safety.json`（生き残り0）
- kamoku：`python3 -m unittest discover -s tools/tests`（58件）、`python3 tools/check-links.py`
- model-reviewer：`cargo test -p model-reviewer --test layout`（11件）、glTF の読み込みの試験
- meibo：`cargo test -p xtask --locked`（61件）、`cargo xtask check-links`（119件）
- 全体：`actionlint`、REUSE（kintai 326・kamoku 525・meibo 469 ファイル）

## 途中で見つけて直したもの

置き場所が変わって壊れる所は、設計の「壊れやすい所」に書いたもののほかに3つあった。

- model-reviewer のヘルプの［場所を写す］は、`repository` から手順書の場所を作る。アプリのフォルダを挟まないと、開けない場所になる。
- meibo の文書のリンク検査は、root の直下に `.git` があるときだけ git の一覧を使っていた。
- kamoku のお試し版を組み立てる道具は、変更の有無をリポジトリ全体で見ていた。

次の3つは、元のリポジトリでも同じように起きる。取り込みの PR の検査で表に出たので、合わせて直した。

- **秘密情報の走査**：gitleaks-action は、履歴ごと取り込む PR で止まる（PR #5）。
- **依存の指摘**：`serde_json` 1.0.154 の脆弱性（RUSTSEC-2026-0649・0650）と、取り下げられた `pin-project-lite`。4つのアプリの `Cargo.lock` を上げた。kintai の `chrono` の「保守が止まった」（RUSTSEC-2026-0543）は例外にした。
- **meibo の公開デモの試験**：一覧の表は月と日を2桁で出すのに、期待値は桁をそろえずに作っていた。月か日が1桁の日にだけ落ちる。

まとめた後の検査の組み方にも、穴が1つあった。main へ続けて push すると、間の実行が打ち切られるか、順番待ちのまま捨てられ、そのアプリの検査が走らない。PR #6 で打ち切りを止め、切り替えの後の PR で、push ごとに別のグループにした。

## リポジトリの設定

- main の保護：PR が必須（承認は0件でよい）。必須の検査は `kintai-gate`・`kamoku-gate`・`model-reviewer-gate`・`meibo-gate`・`secrets`。「main の最新に合わせてから」は求めない。管理者にも適用し、強制 push と削除はできない。
- 秘密の検知と push の保護、非公開の脆弱性報告、脆弱性の通知は有効。
- 保護を掛けた後の PR #6 は、必須の5つが通ってからマージした。meibo だけを変える PR #7 では、他の3つのアプリのジョブは飛ばされ、gate は4つとも成功になった。
- main では、取り込みの後に、4つのアプリとも全部のジョブが1回は成功している（kintai `1a85696b`・meibo `e7c53e76`・kamoku `695beed2`・model-reviewer `0d369849`）。
- Dependabot は、設定を main に入れた直後に動いた。元は kintai 4本・kamoku 7本だった PR が、5本になった。cargo と npm は kintai と kamoku をまたいだ1本ずつ、Actions は全アプリの workflow をまとめた1本。残りの2本は kamoku の版の大きな更新で、そのうち `rusqlite` 0.43.0（#11）は、元のリポジトリの同じ更新（haranishi/kamoku#23）と同じ2つの検査で落ちる。
- kintai の週次の重い試験（`kintai-deep-tests`）は、手動で1回起動して成功した。

## 切り替え

4つとも、元の main が取り込みの時点から進んでいないことを確かめてから行った。

| 元のリポジトリ | 案内の PR | 閉じた PR | 切り替え後の main |
|---|---|---|---|
| haranishi/kintai | #16 | 自動更新の4本 | `c83a6b558e4d` |
| haranishi/kamoku | #24 | 自動更新の7本 | `6ef6fb6bf6fa` |
| haranishi/model-reviewer | #16 | なし | `87a3c1c4bbfa` |
| haranishi/meibo | #22 | #21（このリポジトリの #7 へ移した） | `85213a46dfdd` |

- 案内の PR には、移転先と同じ、依存の指摘への対応を含めた（kintai・kamoku・meibo）。入れないと、案内だけの PR でも依存の検査が落ちる。4つとも、案内をマージした後の main の検査が成功してから、読み取り専用にした。
- 概要欄の先頭に移転先を書き、ホームページ欄を移転先にした。kamoku のホームページ欄は、お試し版へのリンクのままにした。
- model-reviewer 0.1.0 の配布物は、読み取り専用にした後も取得できる（HTTP 200）。
- 元のリポジトリのブランチは消していない。手元の作業フォルダと、どこにも送っていないブランチには触れていない。持ってくる手順は `design.md` にある。

## まだ確かめていないこと

- model-reviewer の配布：タグ `model-reviewer-v<版>` での起動と、下書きの Release の作成は、次の版を出すときに初めて動く。
- model-reviewer には、検査の対象外の「保守が止まった」の指摘が3件ある（`zbus_names`・`zvariant`・`zvariant_derive`）。
