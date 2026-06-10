use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;

use crate::parser::{self, SimpleCmd, Token};
use crate::{builtins, exec, fuzzy, gentle, greet, guard, llm, navi, nl, prompt, signal, util};

const HISTORY_MAX: usize = 1000;

pub struct Shell {
    pub last_status: i32,
    pub history: Vec<String>,
    pub aliases: BTreeMap<String, String>,
    pub jp_words: HashSet<&'static str>,
    pub path_cmds: HashSet<String>,
    pub prev_dir: Option<String>,
    pub last_cmd_head: String,
    pub last_failed: bool,
    pub navi_rot: usize,
    pub exit_code: Option<i32>,
    fail_cmd: String,
    fail_count: u32,
    cheered: bool,
}

impl Shell {
    pub fn new() -> Self {
        let mut sh = Shell {
            last_status: 0,
            history: Vec::new(),
            aliases: BTreeMap::new(),
            jp_words: builtins::JP_DEFAULT_ALIASES.iter().map(|&(k, _)| k).collect(),
            path_cmds: fuzzy::scan_path(),
            prev_dir: None,
            last_cmd_head: String::new(),
            last_failed: false,
            navi_rot: 0,
            exit_code: None,
            fail_cmd: String::new(),
            fail_count: 0,
            cheered: false,
        };
        sh.load_aliases();
        sh.load_history();
        sh
    }

    pub fn run(&mut self) -> i32 {
        let first = navi::welcome_if_first();
        if !first && !util::quiet() {
            println!("{}", greet::startup());
            println!("(こまったら、なにも打たずに Enter すると道案内します)");
        }
        loop {
            print!("{}", prompt::render(self.last_status));
            let _ = std::io::stdout().flush();
            match util::read_line_raw() {
                util::ReadResult::Eof => {
                    println!();
                    greet::goodbye();
                    return self.last_status;
                }
                // Ctrl-C は入力を捨てて静かに次の行へ(features/13)
                util::ReadResult::Interrupted => {
                    println!();
                    continue;
                }
                util::ReadResult::Line(line) => {
                    self.handle_line(&line);
                    if let Some(code) = self.exit_code {
                        greet::goodbye();
                        return code;
                    }
                }
            }
        }
    }

    fn handle_line(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            navi::empty_enter(self);
            return;
        }

        // 履歴展開(!!, !番号, !文字列)
        let expanded = match history_expand(trimmed, &self.history) {
            Ok(Some(l)) => {
                println!("↻ {}", l);
                l
            }
            Ok(None) => trimmed.to_string(),
            Err(msg) => {
                eprintln!("{}", msg);
                self.last_status = 1;
                return;
            }
        };
        self.record_history(&expanded);
        self.eval_line(&expanded, true);
    }

    // 1行を評価して実行する。allow_nl は自然文解釈(features/14)の再帰防止フラグ
    fn eval_line(&mut self, line: &str, allow_nl: bool) {
        let tokens = match parser::tokenize(line, &|n| self.lookup_var(n)) {
            Ok(t) => t,
            Err(e) => {
                gentle::parse_error(&e);
                self.last_status = 1;
                return;
            }
        };
        if tokens.is_empty() {
            return;
        }
        let tokens = match self.expand_aliases(tokens) {
            Ok(t) => t,
            Err(e) => {
                gentle::parse_error(&e);
                self.last_status = 1;
                return;
            }
        };
        if tokens.is_empty() {
            return;
        }
        let cmds = match parser::parse_pipeline(&tokens) {
            Ok(c) => c,
            Err(e) => {
                gentle::parse_error(&e);
                self.last_status = 1;
                return;
            }
        };

        // ひと呼吸確認(対話時のみ)
        if guard::needs_breath(&cmds)
            && !util::guard_off()
            && std::io::stdin().is_terminal()
            && !guard::confirm()
        {
            println!("またいつでもどうぞ 🍃");
            return;
        }

        let head = cmds[0].argv[0].clone();
        let status = self.run_cmds(&cmds, true, line, allow_nl);
        self.after_command(&head, status);
    }

    // $? は直前の終了コード、それ以外は環境変数(features/12)
    fn lookup_var(&self, name: &str) -> Option<String> {
        if name == "?" {
            Some(self.last_status.to_string())
        } else {
            std::env::var(name).ok()
        }
    }

    // エイリアスは先頭トークンだけを展開し、再帰は seen で打ち切る(features/10)
    fn expand_aliases(&self, mut tokens: Vec<Token>) -> Result<Vec<Token>, parser::ParseError> {
        let mut seen: HashSet<String> = HashSet::new();
        loop {
            let Some(first) = tokens.first() else {
                return Ok(tokens);
            };
            if first.op || first.quoted {
                return Ok(tokens);
            }
            let name = first.text.clone();
            if seen.contains(&name) {
                return Ok(tokens);
            }
            let Some(value) = self.aliases.get(&name) else {
                return Ok(tokens);
            };
            if self.jp_words.contains(name.as_str()) && !util::quiet() {
                println!("(`{}` を実行しますね)", value);
            }
            seen.insert(name);
            let mut new_tokens = parser::tokenize(value, &|n| self.lookup_var(n))?;
            new_tokens.extend(tokens.into_iter().skip(1));
            tokens = new_tokens;
        }
    }

    fn run_cmds(&mut self, cmds: &[SimpleCmd], allow_suggest: bool, line: &str, allow_nl: bool) -> i32 {
        if cmds.len() == 1 && builtins::is_builtin(&cmds[0].argv[0]) {
            return builtins::run(self, &cmds[0].argv);
        }
        match exec::run_pipeline(cmds) {
            exec::ExecOutcome::Status(s) => s,
            exec::ExecOutcome::NotFound(name) => {
                if cmds.len() == 1 && allow_suggest {
                    self.handle_not_found(cmds, line, allow_nl)
                } else {
                    gentle::not_found(&name);
                    127
                }
            }
            exec::ExecOutcome::SpawnError(name, kind) => {
                if kind == std::io::ErrorKind::PermissionDenied {
                    gentle::permission_denied(&name);
                } else {
                    eprintln!(
                        "『{}』をうまく実行できませんでした({:?})。もう一度ためしてみてくださいね",
                        name, kind
                    );
                }
                126
            }
        }
    }

    // コマンドラインの先頭トークンが実在するか(PATH・ビルトイン・エイリアス・実在パス)
    fn is_known_command(&self, cmdline: &str) -> bool {
        let Some(head) = cmdline.split_whitespace().next() else {
            return false;
        };
        self.path_cmds.contains(head)
            || builtins::is_builtin(head)
            || self.aliases.contains_key(head)
            || (head.contains('/') && std::path::Path::new(head).exists())
    }

    // 日本語の依頼ならコマンドに言いかえて実行する(features/14)
    fn try_natural_language(&mut self, line: &str) -> Option<i32> {
        if let Some(cmd) = nl::interpret(line) {
            println!("(`{}` を実行しますね)", cmd);
            self.eval_line(&cmd, false);
            return Some(self.last_status);
        }
        // ルールで拾えなければ、ローカル LLM がいるときだけ翻訳を頼む(対話時のみ)
        if llm::enabled() && std::io::stdin().is_terminal() && llm::available() {
            println!("(ローカル LLM に聞いています… ☁️)");
            let Some(cmd) = llm::translate(line) else {
                println!("ごめんなさい、うまく言いかえられませんでした 🍵 コマンドで教えてもらえると確実です");
                return Some(127);
            };
            // 小さいモデルは実在しないコマンドを言うことがあるので、先頭トークンを検証する
            if !self.is_known_command(&cmd) {
                println!(
                    "LLM は `{}` と言っていますが、そういうコマンドは見あたりません 🍵 別の言い方を試してみてくださいね",
                    cmd
                );
                return Some(127);
            }
            print!(
                "もしかして… `{}` でしょうか? そのまま Enter で実行します(やめるなら n) ",
                cmd
            );
            let _ = std::io::stdout().flush();
            if let util::ReadResult::Line(ans) = util::read_line_raw() {
                if ans.trim().is_empty() {
                    self.eval_line(&cmd, false);
                    return Some(self.last_status);
                }
            }
            return Some(127);
        }
        None
    }

    // 見つからないコマンドへの「もしかして」提案(features/05)
    fn handle_not_found(&mut self, cmds: &[SimpleCmd], line: &str, allow_nl: bool) -> i32 {
        if allow_nl && nl::looks_japanese(line) {
            if let Some(status) = self.try_natural_language(line) {
                return status;
            }
            // 日本語の依頼に編集距離の提案は役に立たないので、言い方の案内に切り替える
            gentle::nl_not_understood(line);
            return 127;
        }
        let name = cmds[0].argv[0].clone();
        let mut pool: Vec<String> = self.path_cmds.iter().cloned().collect();
        pool.extend(self.aliases.keys().cloned());
        pool.extend(builtins::NAMES.iter().map(|s| s.to_string()));
        let sugg = fuzzy::suggest(&name, &pool);

        if std::io::stdin().is_terminal() && sugg.first().map(|s| s.1) == Some(1) {
            let cand = sugg[0].0.clone();
            let others: Vec<String> = sugg[1..].iter().map(|(n, _)| format!("`{}`", n)).collect();
            if !others.is_empty() {
                println!("(ほかの心あたり: {})", others.join(" / "));
            }
            print!(
                "もしかして… `{}` のことでしたか? そのまま Enter で実行します(別のことなら n を押してね) ",
                cand
            );
            let _ = std::io::stdout().flush();
            if let util::ReadResult::Line(ans) = util::read_line_raw() {
                if ans.trim().is_empty() {
                    let mut cmds2 = cmds.to_vec();
                    cmds2[0].argv[0] = cand;
                    return self.run_cmds(&cmds2, false, line, false);
                }
            }
            return 127;
        }

        if sugg.is_empty() {
            gentle::not_found(&name);
        } else {
            let list: Vec<String> = sugg.iter().map(|(n, _)| format!("`{}`", n)).collect();
            eprintln!(
                "『{}』というコマンドは見つかりませんでした 🍵 もしかして {} のどれかでしょうか?",
                name,
                list.join(" / ")
            );
        }
        127
    }

    // 終了コードの記録と、連続失敗へのねぎらい(features/09)
    fn after_command(&mut self, head: &str, status: i32) {
        // 子プロセスを止めた Ctrl-C のフラグが、次のプロンプトに持ち越されないように
        signal::take_interrupted();
        self.last_status = status;
        self.last_failed = status != 0;
        self.last_cmd_head = head.to_string();
        if status != 0 {
            if self.fail_cmd == head {
                self.fail_count += 1;
            } else {
                self.fail_cmd = head.to_string();
                self.fail_count = 1;
            }
            if self.fail_count == 4 && !self.cheered && !util::quiet() {
                println!("{}", greet::cheer());
                self.cheered = true;
            }
        } else {
            self.fail_cmd.clear();
            self.fail_count = 0;
        }
    }

    fn record_history(&mut self, line: &str) {
        if self.history.last().map(String::as_str) == Some(line) {
            return;
        }
        self.history.push(line.to_string());
        if self.history.len() > HISTORY_MAX {
            let overflow = self.history.len() - HISTORY_MAX;
            self.history.drain(..overflow);
        }
        self.save_history();
    }

    fn history_path() -> PathBuf {
        util::home_dir().join(".yawaraka_history")
    }

    fn save_history(&self) {
        let mut s = self.history.join("\n");
        s.push('\n');
        let _ = fs::write(Self::history_path(), s);
    }

    // 壊れた履歴ファイルでも起動は失敗させない(読めた分だけ使う)
    fn load_history(&mut self) {
        if let Ok(s) = fs::read_to_string(Self::history_path()) {
            self.history = s.lines().filter(|l| !l.is_empty()).map(str::to_string).collect();
            if self.history.len() > HISTORY_MAX {
                let overflow = self.history.len() - HISTORY_MAX;
                self.history.drain(..overflow);
            }
        }
    }

    fn alias_path() -> PathBuf {
        util::home_dir().join(".yawaraka_aliases")
    }

    // ファイルがあればそれだけを使う(unalias の削除も再起動後に残るように)。
    // ない初回だけデフォルトの日本語語彙を投入する。
    fn load_aliases(&mut self) {
        match fs::read_to_string(Self::alias_path()) {
            Ok(s) => {
                for line in s.lines() {
                    if let Some((k, v)) = line.split_once('=') {
                        if !k.is_empty() {
                            self.aliases.insert(k.to_string(), v.to_string());
                        }
                    }
                }
            }
            Err(_) => {
                for &(k, v) in builtins::JP_DEFAULT_ALIASES {
                    self.aliases.insert(k.to_string(), v.to_string());
                }
            }
        }
    }

    pub fn save_aliases(&self) {
        let mut s = String::new();
        for (k, v) in &self.aliases {
            s.push_str(k);
            s.push('=');
            s.push_str(v);
            s.push('\n');
        }
        let _ = fs::write(Self::alias_path(), s);
    }
}

// 履歴展開。展開が起きたら Ok(Some(展開後)) を返す(features/08)。
pub fn history_expand(line: &str, history: &[String]) -> Result<Option<String>, String> {
    if !line.starts_with('!') || line == "!" {
        return Ok(None);
    }
    if line == "!!" {
        return history
            .last()
            .cloned()
            .map(Some)
            .ok_or_else(|| "まだ履歴がありません。なにか1つ実行してみてくださいね".to_string());
    }
    let rest = &line[1..];
    if let Ok(n) = rest.parse::<usize>() {
        if n >= 1 && n <= history.len() {
            return Ok(Some(history[n - 1].clone()));
        }
        return Err("その番号のコマンドは見つかりませんでした。`history` でふりかえってみてくださいね".to_string());
    }
    if let Some(h) = history.iter().rev().find(|h| h.starts_with(rest)) {
        return Ok(Some(h.clone()));
    }
    Err(format!(
        "『{}』で始まるコマンドは履歴に見つかりませんでした。`history` でふりかえってみてくださいね",
        rest
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hist() -> Vec<String> {
        vec!["ls -la".to_string(), "echo hi".to_string(), "cargo build".to_string()]
    }

    #[test]
    fn bang_bang_returns_last() {
        assert_eq!(history_expand("!!", &hist()).unwrap(), Some("cargo build".to_string()));
    }

    #[test]
    fn bang_number() {
        assert_eq!(history_expand("!1", &hist()).unwrap(), Some("ls -la".to_string()));
        assert!(history_expand("!42", &hist()).is_err());
    }

    #[test]
    fn bang_prefix_finds_latest_match() {
        assert_eq!(history_expand("!ec", &hist()).unwrap(), Some("echo hi".to_string()));
        assert!(history_expand("!zzz", &hist()).is_err());
    }

    #[test]
    fn normal_line_passes_through() {
        assert_eq!(history_expand("ls", &hist()).unwrap(), None);
        assert_eq!(history_expand("!!", &[]).is_err(), true);
    }
}
