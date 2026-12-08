# 検証の記録：4つのリポジトリを1つにまとめる

2026-12-08 に実施した。取り込みは PR #1〜#4、共通の検査の直しは PR #5、仕上げは PR #6。

## 取り込んだ中身は、元の main と同じ

| アプリ | 元の main | 元のコミット数 | 取り込みのマージ | `apps/<名前>` の tree |
|---|---|---|---|---|
| kintai | `70b1fa08e8ee` | 13 | `564ef521ee81` | `2e0f1ee20939` |
| kamoku | `68941206547e` | 54 | `3d3ec3f8888d` | `c7af7e8cc33f` |
| model-reviewer | `68e2fed54d04` | 199 | `b6a96eb04f0a` | `fd40a14cb983` |
| meibo | `9cdeae16e07f` | 108 | `346e28da2520` | `58ac216bd99b` |

元のリポジトリを GitHub から取り直して `git rev-parse 'main^{tree}'` を計算し、このリポジトリの `git rev-parse <取り込みのマージ>:apps/<名前>` と比べた。4つとも一致した。書き直した後のコミット数も元と同じで、対応表（`commit-map/`）の行数と合う。

取り込みのマージより後のコミットは、置き場所に合わせた直しと、下の「途中で見つけて直したもの」である。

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

## まだ確かめていないこと

- model-reviewer の配布：タグ `model-reviewer-v<版>` での起動と、下書きの Release の作成は、次の版を出すときに初めて動く。
- Dependabot：アプリをまたいだ1つの PR として届くかは、最初の週次の実行で分かる。
- model-reviewer には、検査の対象外の「保守が止まった」の指摘が3件ある（`zbus_names`・`zvariant`・`zvariant_derive`）。
