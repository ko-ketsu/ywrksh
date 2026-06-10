# CLAUDE.md — Yawaraka Shell (ywrksh)

「堅苦しい Shell をもっと柔らかくする」シェル。コンセプトは CONCEPT.md、
機能要件は features/*.md(索引: features/README.md)。実装は必ず features を起点にする。

## 決まりごと(常に守る)

- 実行ファイル名は **ywrksh**(Cargo package 名 = `ywrksh`)。
  `cargo build` で `target/debug/ywrksh` ができ、それを実行して使う
- Rust 標準ライブラリのみ。**外部クレートは原則追加しない**。
  唯一の例外は `libc`(SIGINT 処理のため。2026-06-10 ユーザー承認)。これ以上は増やさない
- 機能の追加・変更は features/*.md を起点にする。実装と仕様がずれたら features 側も更新し、
  features/README.md の索引も直す
- どんな入力でもシェル本体はパニックしない(ユーザー入力の経路で unwrap/expect を使わない)
- シェル自身が出すメッセージは日本語でやさしく(features/04-gentle-errors.md のトーン)。
  外部コマンドの出力(stdout/stderr)は改変しない
- やわらか演出には必ず逃げ道を用意する:
  - `YAWARAKA_PLAIN=1` … プロンプトの絵文字なし
  - `YAWARAKA_QUIET=1` … あいさつ・ねぎらい・ナビをすべて無効化
  - `YAWARAKA_GUARD=off` … 危険コマンドのひと呼吸確認を無効化
- 対話前提の機能(もしかして提案の Enter 実行・ひと呼吸確認)は stdin が端末のときだけ動く。
  パイプ・スクリプト実行時は確認なしで通常のシェルとして振る舞う

## ビルド・テスト

```sh
cargo build            # → target/debug/ywrksh
cargo test             # パーサ・編集距離・履歴展開などの単体テスト
./target/debug/ywrksh  # 起動
```

## 構成

| ファイル | 役割 | 対応 feature |
|---|---|---|
| src/main.rs | エントリポイント | - |
| src/shell.rs | REPL ループ・シェル状態・履歴・エイリアス展開 | 01, 08, 10 |
| src/parser.rs | トークナイザ(クォート対応)・パイプライン/リダイレクト解析 | 01, 07 |
| src/exec.rs | 外部コマンド・パイプライン実行 | 01, 07 |
| src/builtins.rs | cd/pwd/exit/export/unset/history/alias/unalias/たすけて/はじめて | 02, 08, 10 |
| src/prompt.rs | やわらかプロンプト | 03 |
| src/gentle.rs | やさしいエラーメッセージ | 04 |
| src/fuzzy.rs | PATH スキャン・編集距離・もしかして提案 | 05 |
| src/guard.rs | 危険コマンドのひと呼吸確認 | 06 |
| src/greet.rs | あいさつ・ねぎらい | 09 |
| src/navi.rs | 初回ウェルカム・空 Enter 道案内 | 11 |
| src/expand.rs | ワイルドカード展開(`*` `?`) | 12 |
| src/signal.rs | SIGINT ハンドラ(libc 使用) | 13 |
| src/nl.rs | 日本語の依頼をコマンドに変換(ルールベース) | 14 |
| src/llm.rs | ローカル LLM(Ollama 互換 API)クライアント。TcpStream 直叩き | 14 |
| src/util.rs | HOME・時刻・乱数・チルダ展開・EINTR を区別する行読み | - |

## 状態ファイル(ユーザーの $HOME 直下)

- `~/.yawaraka_history` — コマンド履歴(最大 1000 件)
- `~/.yawaraka_aliases` — エイリアス(ファイルがない初回はデフォルトの日本語語彙を投入)
- `~/.yawaraka_welcomed` — 初回ウェルカム表示済みマーカー

## 決定ログ

- 2026-06-10: 実行ファイル名は `ywrksh` とする(ユーザー決定)
- 2026-06-10: features は 11 個。実装は features/README.md の推奨順に従った
- 2026-06-10: 編集距離は転置(隣接文字の入れ替え)を 1 と数える OSA 版で実装
  (`sl` → `ls` を距離 1 にするため)。features/05 の仕様も同時更新
- 2026-06-10: ローカル時刻の取得は std だけではできないため、外部コマンド `date +%H` を呼び、
  失敗時は UTC にフォールバックする(外部クレート禁止ルールとの折り合い)
- 2026-06-10: グロブ(`*` `?`)と変数展開(`$VAR` `${VAR}` `$?`)を実装(feature 12)。
  word splitting はしない。`[a-z]` 文字クラスは未対応(必要になったら別 feature)
- 2026-06-10: Ctrl-C 対応(feature 13)のため `libc` を依存に追加(ユーザー承認)。
  SIGINT はフラグを立てるだけのハンドラで受け、行読みは libc::read 直叩きで EINTR を区別する。
  子プロセスは exec 時にハンドラが既定に戻るので Ctrl-C で普通に止まる
- 2026-06-10: 自然文コマンド(feature 14)。command not found + 日本語のときだけ発動し、
  ルールベース(src/nl.rs)→ ローカル LLM の順で解釈する。
  LLM は Ollama 互換 API を std::net::TcpStream + HTTP/1.0 で直接叩く(クレート追加なし、
  HTTP/1.0 なら chunked が来ないため)。JSON も最小限の自前実装。
  接続先 `YAWARAKA_LLM_URL`(既定 127.0.0.1:11434)、モデル `YAWARAKA_LLM_MODEL`、
  `YAWARAKA_LLM=off` で無効化。
  ルール変換は即実行(変換結果は必ず表示)、LLM 案は必ず Enter 確認。LLM は対話時のみ
- 2026-06-10: 実機 ollama(qwen2.5:0.5b)で検証して LLM まわりを修正。
  (1) `/api/generate` + 素のプロンプトでは 0.5B が幻覚コマンド(`filelist` 等)を返すため、
  `/api/chat` + few-shot 会話例 + temperature 0 に変更(`/api/generate` + few-shot 連結文では
  例文の `df -h` を丸写しするだけで全滅だった)。
  (2) LLM の出した先頭トークンが PATH・ビルトイン・エイリアスに実在しないときは提案しない。
  (3) nl.rs のルールは対象が実在パスか パスらしい名前(`.` `/` `~`)のときだけ発動
  (「メモリの使用量を見たい」→ `cat メモリの使用量` の誤発動防止。抽象的な依頼は LLM へ)。
  (4) 「Xという名前のファイルを探して」の修飾(という名前の…)は対象名から除去
- 2026-06-10: 既定モデルを `qwen3.5:0.8b` に変更(ユーザー決定)。実機検証で分かった注意点:
  (1) qwen3 系は thinking モデルで、放っておくと思考にトークンを使い切り答えが空になる
  (1024 トークンでも足りず 30 秒かかる)→ `think: false` を常に送る(非 thinking モデルに
  送っても無害なのは確認済み)。
  (2) qwen3.5 は few-shot を会話ターンで渡すと最初の例の `df -h` を丸写しする
  (「メモリの使用量を見たい」に対する完全一致の例があっても無視する)。
  例文を1つの user メッセージにまとめたインライン形式なら正答する → インライン形式に変更。
  (3) それでも `&&`・`$()`・散文・`<hostname>` プレースホルダは出るので sanitize で拒否
  (ywrksh は `&&` や `;` を解釈しないため、通すと誤実行になる)。
  (4) モデル未導入時は `/api/pull` で自動取得(進捗%表示、Ctrl-C 中断可、失敗時は手動手順を案内)
