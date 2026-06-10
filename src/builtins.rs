use std::env;

use crate::shell::Shell;
use crate::{navi, util};

pub const NAMES: &[&str] = &[
    "cd", "pwd", "exit", "export", "unset", "history", "alias", "unalias", "たすけて", "はじめて",
];

// features/10-soft-aliases.md のやわらか語彙(ユーザーが上書き・削除できる)
pub const JP_DEFAULT_ALIASES: &[(&str, &str)] = &[
    ("みせて", "ls"),
    ("どこ", "pwd"),
    ("もどる", "cd -"),
    ("おうち", "cd ~"),
    ("きれいに", "clear"),
    ("おつかれ", "exit"),
    ("おやすみ", "exit"),
];

pub fn is_builtin(name: &str) -> bool {
    NAMES.contains(&name)
}

pub fn run(shell: &mut Shell, argv: &[String]) -> i32 {
    match argv[0].as_str() {
        "cd" => cd(shell, &argv[1..]),
        "pwd" => pwd(),
        "exit" => {
            let code = argv.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            shell.exit_code = Some(code);
            0
        }
        "export" => export(&argv[1..]),
        "unset" => {
            for name in &argv[1..] {
                env::remove_var(name);
            }
            0
        }
        "history" => history(shell, &argv[1..]),
        "alias" => alias(shell, &argv[1..]),
        "unalias" => unalias(shell, &argv[1..]),
        "たすけて" => {
            help();
            0
        }
        "はじめて" => {
            navi::print_welcome();
            0
        }
        _ => 0,
    }
}

fn pwd() -> i32 {
    match env::current_dir() {
        Ok(d) => {
            println!("{}", d.display());
            0
        }
        Err(_) => {
            eprintln!("いまいる場所がわかりませんでした 🍃");
            1
        }
    }
}

fn cd(shell: &mut Shell, args: &[String]) -> i32 {
    let target = match args.first().map(String::as_str) {
        None => util::home_dir().to_string_lossy().into_owned(),
        Some("-") => match shell.prev_dir.clone() {
            Some(p) => {
                println!("{}", p);
                p
            }
            None => {
                println!("まだ前にいた場所をおぼえていません 🍃 一度 cd で移動すると、もどれるようになります");
                return 1;
            }
        },
        Some(p) => p.to_string(),
    };
    let old = env::current_dir()
        .ok()
        .map(|p| p.to_string_lossy().into_owned());
    if env::set_current_dir(&target).is_ok() {
        shell.prev_dir = old;
        if let Ok(d) = env::current_dir() {
            env::set_var("PWD", d);
        }
        0
    } else {
        eprintln!("そのディレクトリは見つかりませんでした 🍃 場所を確認してみてくださいね(`みせて` で一覧できます)");
        1
    }
}

fn export(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("`export NAME=VALUE` の形で教えてくださいね");
        return 1;
    }
    let mut status = 0;
    for arg in args {
        match arg.split_once('=') {
            Some((name, value)) if !name.is_empty() => env::set_var(name, value),
            _ => {
                eprintln!("『{}』は `NAME=VALUE` の形ではないみたいです", arg);
                status = 1;
            }
        }
    }
    status
}

fn history(shell: &Shell, args: &[String]) -> i32 {
    let n = args
        .first()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(shell.history.len());
    let start = shell.history.len().saturating_sub(n);
    for (i, cmd) in shell.history.iter().enumerate().skip(start) {
        println!("{:5}  {}", i + 1, cmd);
    }
    0
}

fn alias(shell: &mut Shell, args: &[String]) -> i32 {
    if args.is_empty() {
        for (k, v) in &shell.aliases {
            println!("alias {}='{}'", k, v);
        }
        return 0;
    }
    let mut status = 0;
    let mut changed = false;
    for arg in args {
        match arg.split_once('=') {
            Some((name, value)) if !name.is_empty() => {
                shell.aliases.insert(name.to_string(), value.to_string());
                changed = true;
            }
            _ => match shell.aliases.get(arg) {
                Some(v) => println!("alias {}='{}'", arg, v),
                None => {
                    println!(
                        "『{}』というエイリアスはまだありません。`alias 名前='コマンド'` で作れます",
                        arg
                    );
                    status = 1;
                }
            },
        }
    }
    if changed {
        shell.save_aliases();
    }
    status
}

fn unalias(shell: &mut Shell, args: &[String]) -> i32 {
    let mut status = 0;
    for arg in args {
        if shell.aliases.remove(arg).is_none() {
            println!("『{}』というエイリアスは見つかりませんでした", arg);
            status = 1;
        }
    }
    shell.save_aliases();
    status
}

fn help() {
    println!("ここでよく使うことば 🍵");
    println!();
    println!("  みせて      … いまの場所になにがあるか一覧する(ls)");
    println!("  どこ        … いまいる場所を表示する(pwd)");
    println!("  cd 名前     … そのディレクトリ(フォルダ)に入る");
    println!("  もどる      … さっきまでいた場所にもどる(cd -)");
    println!("  おうち      … ホームディレクトリに帰る(cd ~)");
    println!("  きれいに    … 画面をまっさらにする(clear)");
    println!("  history     … いままで打ったコマンドをふりかえる");
    println!("  おつかれ    … シェルを終了する(exit)");
    println!();
    println!("  はじめて    … はじめての案内をもういちど見る");
    println!("  alias 名前='コマンド' で自分のことばも作れます");
    println!();
    println!("こまったら、なにも打たずに Enter すると道案内します 🌿");
}
