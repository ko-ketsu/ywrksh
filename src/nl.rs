use std::path::Path;

// ひらがな・カタカナ・漢字を含むか(features/14 の発動条件)
pub fn looks_japanese(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c as u32, 0x3040..=0x30FF | 0x4E00..=0x9FFF))
}

fn clean(t: &str) -> String {
    t.trim()
        .trim_matches(|c: char| c == '「' || c == '」' || c == '"' || c == '\'')
        .trim()
        .to_string()
}

fn strip(l: &str, suf: &str) -> Option<String> {
    l.strip_suffix(suf).map(clean).filter(|t| !t.is_empty())
}

// 実在するパスか、パスらしい名前(拡張子・スラッシュ・~)か。
// 「メモリの使用量を見たい」のような抽象的な依頼にルールが誤発動しないための関門。
// 当てはまらない依頼は LLM フォールバックに回る。
fn concrete_path(t: &str) -> bool {
    Path::new(t).exists() || t.contains('/') || t.contains('.') || t.starts_with('~')
}

fn quote(t: &str) -> String {
    if t.chars()
        .any(|c| c.is_whitespace() || "|<>$*?'\"&;()".contains(c))
    {
        format!("'{}'", t.replace('\'', "'\\''"))
    } else {
        t.to_string()
    }
}

// 日本語の依頼をコマンドに変換する。解釈できなければ None(features/14 第1段)。
pub fn interpret(line: &str) -> Option<String> {
    let l = line.trim().replace('　', " ");
    let l = l
        .trim_end_matches(['。', '.', '!', '!', '?', '?'])
        .trim()
        .to_string();

    // 行全体で決まるもの
    for (p, cmd) in [
        ("いまどこ", "pwd"),
        ("今どこ", "pwd"),
        ("ここはどこ", "pwd"),
        ("助けて", "たすけて"),
        ("ヘルプ", "たすけて"),
        ("使い方を教えて", "たすけて"),
    ] {
        if l == p {
            return Some(cmd.to_string());
        }
    }

    // 「Xになにがある?」
    for suf in [
        "になにがあるか見たい",
        "になにがあるかみたい",
        "になにがある",
        "に何がある",
        "の中を見たい",
        "の中をみたい",
    ] {
        if let Some(t) = strip(&l, suf) {
            if concrete_path(&t) {
                return Some(format!("ls {}", quote(&t)));
            }
        }
    }
    if ["なにがある", "何がある", "ファイルの一覧", "ファイル一覧", "一覧を見せて"]
        .iter()
        .any(|p| l.contains(p))
    {
        return Some("ls".to_string());
    }

    // 読む(ディレクトリなら一覧)
    for suf in [
        "の中身を見たい",
        "の中身をみたい",
        "の中身を見せて",
        "の中身をみせて",
        "の中身を読みたい",
        "の中身",
        "の内容を見たい",
        "の内容を見せて",
        "の内容",
        "を見たい",
        "をみたい",
        "を見せて",
        "をみせて",
        "を読みたい",
        "をよみたい",
        "を読んで",
        "をよんで",
        "を開いて",
        "をひらいて",
        "を表示して",
    ] {
        if let Some(t) = strip(&l, suf) {
            if concrete_path(&t) {
                return Some(if Path::new(&t).is_dir() {
                    format!("ls {}", quote(&t))
                } else {
                    format!("cat {}", quote(&t))
                });
            }
        }
    }

    // 移動(「AをBに移動して」は mv、「Xに移動して」は cd)
    for suf in ["に移動して", "へ移動して", "に移動したい", "に動かして"] {
        if let Some(rest) = strip(&l, suf) {
            if let Some((a, b)) = rest.rsplit_once('を') {
                let a = a.trim();
                if concrete_path(a) {
                    return Some(format!("mv {} {}", quote(a), quote(b.trim())));
                }
                continue;
            }
            let t = go_target(&rest);
            if concrete_path(&t) {
                return Some(format!("cd {}", quote(&t)));
            }
        }
    }
    for suf in [
        "に行きたい",
        "にいきたい",
        "へ行きたい",
        "に入りたい",
        "にはいりたい",
        "に行って",
        "にいって",
        "へ行って",
        "にもどりたい",
        "に戻りたい",
    ] {
        if let Some(t) = strip(&l, suf) {
            let t = go_target(&t);
            if concrete_path(&t) {
                return Some(format!("cd {}", quote(&t)));
            }
        }
    }

    // リネーム
    for suf in ["にリネームして", "に名前を変えて", "に改名して"] {
        if let Some(rest) = strip(&l, suf) {
            if let Some((a, b)) = rest.rsplit_once('を') {
                let a = a.trim();
                if concrete_path(a) {
                    return Some(format!("mv {} {}", quote(a), quote(b.trim())));
                }
            }
        }
    }

    // コピー
    for suf in ["にコピーして", "へコピーして", "にコピーしたい"] {
        if let Some(rest) = strip(&l, suf) {
            if let Some((a, b)) = rest.rsplit_once('を') {
                let a = a.trim();
                if concrete_path(a) {
                    let flag = if Path::new(a).is_dir() { "-r " } else { "" };
                    return Some(format!("cp {}{} {}", flag, quote(a), quote(b.trim())));
                }
            }
        }
    }

    // 削除(ガード 06 は実行時に通常どおり効く)
    for suf in [
        "を消したい",
        "をけしたい",
        "を消して",
        "をけして",
        "を削除して",
        "を削除したい",
        "を捨てて",
    ] {
        if let Some(t) = strip(&l, suf) {
            if concrete_path(&t) {
                return Some(if Path::new(&t).is_dir() {
                    format!("rm -r {}", quote(&t))
                } else {
                    format!("rm {}", quote(&t))
                });
            }
        }
    }

    // 作成
    for suf in [
        "というディレクトリを作って",
        "というディレクトリをつくって",
        "というフォルダを作って",
        "というフォルダをつくって",
    ] {
        if let Some(t) = strip(&l, suf) {
            return Some(format!("mkdir {}", quote(&t)));
        }
    }
    for suf in ["というファイルを作って", "というファイルをつくって"] {
        if let Some(t) = strip(&l, suf) {
            return Some(format!("touch {}", quote(&t)));
        }
    }
    for suf in ["を作って", "をつくって", "を作りたい"] {
        if let Some(t) = strip(&l, suf) {
            // 拡張子っぽければファイル、そうでなければディレクトリ
            return Some(if t.contains('.') {
                format!("touch {}", quote(&t))
            } else {
                format!("mkdir {}", quote(&t))
            });
        }
    }

    // 探す
    for suf in [
        "を探して",
        "をさがして",
        "を探したい",
        "を見つけて",
        "はどこにあるの",
        "はどこにある",
        "はどこ",
        "ってどこにある",
        "ってどこ",
    ] {
        if let Some(t) = strip(&l, suf) {
            // 「CLAUDE.mdという名前のファイル」→「CLAUDE.md」
            let t = [
                "という名前のファイル",
                "という名前のフォルダ",
                "という名前のディレクトリ",
                "という名前",
                "というファイル",
                "というフォルダ",
                "というディレクトリ",
            ]
            .iter()
            .find_map(|d| t.strip_suffix(d))
            .map(clean)
            .unwrap_or(t);
            if !t.is_empty() {
                return Some(format!("find . -name {}", quote(&t)));
            }
        }
    }

    // 実行
    for suf in ["を実行して", "を実行したい", "を動かして", "をうごかして"] {
        if let Some(t) = strip(&l, suf) {
            return Some(t);
        }
    }

    None
}

fn go_target(t: &str) -> String {
    match t {
        "上" | "うえ" | "ひとつ上" | "一つ上" => "..".to_string(),
        "ホーム" | "おうち" | "家" => "~".to_string(),
        _ => t.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn japanese_detection() {
        assert!(looks_japanese("CLAUDE.mdの中身を見たい"));
        assert!(looks_japanese("テスト"));
        assert!(!looks_japanese("ls -la"));
    }

    #[test]
    fn read_intent() {
        // CLAUDE.md はリポジトリ直下に実在するファイル
        assert_eq!(
            interpret("CLAUDE.mdの中身を見たい"),
            Some("cat CLAUDE.md".to_string())
        );
        assert_eq!(
            interpret("foo.txtを開いて"),
            Some("cat foo.txt".to_string())
        );
        // src はディレクトリなので ls になる
        assert_eq!(interpret("srcの中身を見たい"), Some("ls src".to_string()));
    }

    #[test]
    fn go_and_move_intent() {
        assert_eq!(interpret("/tmpに行きたい"), Some("cd /tmp".to_string()));
        assert_eq!(interpret("上に行きたい"), Some("cd ..".to_string()));
        assert_eq!(
            interpret("a.txtをb.txtに移動して"),
            Some("mv a.txt b.txt".to_string())
        );
        assert_eq!(
            interpret("a.txtをb.txtにリネームして"),
            Some("mv a.txt b.txt".to_string())
        );
    }

    #[test]
    fn make_delete_find_intent() {
        assert_eq!(
            interpret("テストというフォルダを作って"),
            Some("mkdir テスト".to_string())
        );
        assert_eq!(interpret("memo.txtを作って"), Some("touch memo.txt".to_string()));
        assert_eq!(interpret("ログ.txtを消して"), Some("rm ログ.txt".to_string()));
        assert_eq!(
            interpret("READMEを探して"),
            Some("find . -name README".to_string())
        );
        assert_eq!(
            interpret("CLAUDE.mdという名前のファイルを探して"),
            Some("find . -name CLAUDE.md".to_string())
        );
        assert_eq!(
            interpret("main.rsはどこ?"),
            Some("find . -name main.rs".to_string())
        );
    }

    #[test]
    fn whole_line_and_run_intent() {
        assert_eq!(interpret("いまどこ?"), Some("pwd".to_string()));
        assert_eq!(interpret("助けて"), Some("たすけて".to_string()));
        assert_eq!(
            interpret("cargo buildを実行して"),
            Some("cargo build".to_string())
        );
    }

    #[test]
    fn unknown_returns_none() {
        assert_eq!(interpret("こんにちは"), None);
        assert_eq!(interpret("ディスクの空きを教えて"), None);
    }

    #[test]
    fn abstract_requests_fall_through_to_llm() {
        // 実在しない・パスらしくもない対象にはルールが発動しない(LLM に回す)
        assert_eq!(interpret("メモリの使用量を見たい"), None);
        assert_eq!(interpret("東京に行きたい"), None);
        assert_eq!(interpret("悲しみを消して"), None);
        assert_eq!(interpret("夢を実現に移動して"), None);
    }

    #[test]
    fn targets_with_spaces_are_quoted() {
        assert_eq!(
            interpret("my file.txtを開いて"),
            Some("cat 'my file.txt'".to_string())
        );
    }
}
