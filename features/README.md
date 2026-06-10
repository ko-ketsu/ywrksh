# Yawaraka Shell — Features 一覧

CONCEPT.md のコンセプト「堅苦しい Shell をもっと柔らかくする」を満たすための機能要件。
各ファイルに概要・要件・やわらかポイント・受け入れ基準を記載している。

## 一覧

| # | ファイル | 機能 | 種別 |
|---|---|---|---|
| 01 | [01-repl.md](01-repl.md) | 基本 REPL とコマンド実行 | 基盤 |
| 02 | [02-builtins.md](02-builtins.md) | ビルトインコマンド(cd, exit, export など) | 基盤 |
| 03 | [03-soft-prompt.md](03-soft-prompt.md) | やわらかプロンプト | やわらか |
| 04 | [04-gentle-errors.md](04-gentle-errors.md) | やさしいエラーメッセージ | やわらか |
| 05 | [05-fuzzy-forgiveness.md](05-fuzzy-forgiveness.md) | タイポゆるし(もしかして提案) | やわらか |
| 06 | [06-soft-guard.md](06-soft-guard.md) | 危険コマンドのやんわり確認 | やわらか |
| 07 | [07-pipes-redirects.md](07-pipes-redirects.md) | パイプとリダイレクト | 基盤 |
| 08 | [08-history.md](08-history.md) | 履歴とふりかえり(history, !!) | 基盤 |
| 09 | [09-greetings.md](09-greetings.md) | あいさつとねぎらい | やわらか |
| 10 | [10-soft-aliases.md](10-soft-aliases.md) | ふんわりエイリアスと日本語コマンド | やわらか |
| 11 | [11-navigation.md](11-navigation.md) | おみちびきナビ(初見の人への道案内) | やわらか |
| 12 | [12-expansion.md](12-expansion.md) | 展開($VAR・グロブ) | 基盤 |
| 13 | [13-signals.md](13-signals.md) | Ctrl-C にやわらかく耐える | 基盤 |
| 14 | [14-natural-language.md](14-natural-language.md) | 日本語でおねがい(自然文コマンド) | やわらか |

## 推奨実装順

依存関係を考慮した順序:

1. **01 → 02 → 04**: まず動くシェルとやさしいエラーを作る(コンセプトの核)
2. **03 → 09**: 見た目と声かけで「やわらかさ」を出す
3. **07 → 08**: 実用機能を固める(07 は 01 のパーサー拡張)
4. **05 → 06 → 10**: 提案・確認・語彙の対話的機能(02/04 の仕組みの上に乗る)
5. **11**: おみちびきナビ(10 の日本語語彙とヘルプを前提とするため最後)
6. **12 → 13**: 展開とシグナル(基盤の仕上げ。01/07 のパーサー・実行系の拡張)
7. **14**: 日本語でおねがい(05 の not-found フックの上に乗る)

## 共通ルール(CONCEPT.md より)

- Rust で実装し、外部ライブラリは原則使わない — `std` のみ
  (例外: シグナル処理に必要な `libc` のみ許可。2026-06-10 ユーザー承認)
- すべての「やわらか」演出は環境変数で無効化できる逃げ道を用意する
  (`YAWARAKA_PLAIN`, `YAWARAKA_QUIET`, `YAWARAKA_GUARD`)
- エラーや想定外の入力でシェル本体がパニックしてはならない
