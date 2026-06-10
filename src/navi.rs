use std::fs;
use std::path::Path;

use crate::shell::Shell;
use crate::util;

// 初回起動ならウェルカムを表示して true を返す(features/11-navigation.md)。
pub fn welcome_if_first() -> bool {
    if util::quiet() {
        return false;
    }
    let marker = util::home_dir().join(".yawaraka_welcomed");
    if marker.exists() {
        return false;
    }
    print_welcome();
    let _ = fs::write(&marker, "welcomed\n");
    true
}

pub fn print_welcome() {
    println!("はじめまして、Yawaraka Shell (ywrksh) です 🌱");
    println!("ここは「コンピュータとおしゃべりする場所」です。むずかしくありません。");
    println!();
    println!("まずはこのどれかを打って Enter してみてください:");
    println!();
    println!("  みせて   … いまいる場所になにがあるか見てみる");
    println!("  どこ     … いま自分がどこにいるか確かめる");
    println!("  たすけて … できることをもっと知る");
    println!();
    println!("こまったら、いつでも空っぽのまま Enter してください。道案内します。");
}

// 空 Enter の道案内。いまの状況を見て 2〜3 個だけ提案する。
pub fn empty_enter(shell: &mut Shell) {
    if util::quiet() {
        return;
    }

    // 直前の失敗からの立て直しは最優先で固定表示
    let pinned: Option<(String, String)> = if shell.last_failed {
        if shell.last_cmd_head == "cd" {
            Some((
                "みせて".into(),
                "いまの場所にあるディレクトリ名を確かめてみましょう".into(),
            ))
        } else {
            Some((
                "たすけて".into(),
                "さっきはうまくいかなかったみたいですね。できることを見てみましょう".into(),
            ))
        }
    } else {
        None
    };

    // いまの状況に合わせた提案は優先して見せる
    let mut contextual: Vec<(String, String)> = Vec::new();
    if matches!(shell.last_cmd_head.as_str(), "ls" | "みせて") {
        contextual.push((
            "cat 名前".into(),
            "気になるファイルの中身を読んでみる".into(),
        ));
    }
    if Path::new("Cargo.toml").exists() {
        contextual.push((
            "cargo run".into(),
            "Rust のプロジェクトみたいですね。動かしてみる".into(),
        ));
    }
    if Path::new(".git").exists() {
        contextual.push((
            "git status".into(),
            "このプロジェクトのいまのようすを見る".into(),
        ));
    }

    let mut generic: Vec<(String, String)> = Vec::new();
    let entries: Vec<fs::DirEntry> = fs::read_dir(".")
        .map(|rd| rd.flatten().collect())
        .unwrap_or_default();
    if entries.is_empty() {
        generic.push((
            "mkdir 名前".into(),
            "あたらしい部屋(ディレクトリ)を作る".into(),
        ));
        generic.push(("cd ..".into(), "ひとつ上の場所にもどる".into()));
    } else {
        generic.push((
            "みせて".into(),
            "いまの場所(カレントディレクトリ)になにがあるか見てみる".into(),
        ));
        generic.push((
            "cd 名前".into(),
            "気になるディレクトリの中に入ってみる".into(),
        ));
    }
    generic.push(("たすけて".into(), "できることをもっと知る".into()));

    let mut picked: Vec<(String, String)> = Vec::new();
    if let Some(p) = pinned {
        picked.push(p);
    }
    // 文脈依存の提案はローテーションさせず先に出す
    for c in &contextual {
        if picked.len() >= 3 {
            break;
        }
        if !picked.iter().any(|(cmd, _)| cmd == &c.0) {
            picked.push(c.clone());
        }
    }
    // 残りは毎回開始位置をずらして、同じ提案ばかりにならないようにする
    let n = generic.len();
    let mut idx = 0;
    while picked.len() < 3 && idx < n {
        let cand = &generic[(shell.navi_rot + idx) % n];
        idx += 1;
        if picked.iter().any(|(c, _)| c == &cand.0) {
            continue;
        }
        picked.push(cand.clone());
    }
    shell.navi_rot += 1;

    println!("つぎの一歩は、このあたりはどうでしょう 🌿");
    for (c, d) in &picked {
        println!("  {}  … {}", c, d);
    }
}
