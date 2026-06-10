use std::io::Write;
use std::path::Path;

use crate::parser::{RedirKind, SimpleCmd};
use crate::util;

// 「ひと呼吸コマンド」の検出(features/06-soft-guard.md)。
pub fn needs_breath(cmds: &[SimpleCmd]) -> bool {
    let home = util::home_dir().to_string_lossy().into_owned();
    for cmd in cmds {
        let name = cmd.argv[0].as_str();
        if name == "rm" {
            let mut recursive = false;
            let mut force = false;
            let mut risky_target = false;
            for arg in &cmd.argv[1..] {
                let arg = arg.as_str();
                if arg == "--recursive" {
                    recursive = true;
                } else if arg == "--force" {
                    force = true;
                } else if arg.starts_with('-') && !arg.starts_with("--") {
                    if arg.contains('r') || arg.contains('R') {
                        recursive = true;
                    }
                    if arg.contains('f') {
                        force = true;
                    }
                } else if arg == "/" || arg == "*" || arg == "~" || arg == home {
                    risky_target = true;
                }
            }
            if (recursive && force) || risky_target || cmd.bare_star {
                return true;
            }
        }
        if name == "chmod"
            && cmd.argv.iter().any(|a| a.as_str() == "-R")
            && cmd.argv.iter().any(|a| a.as_str() == "777")
        {
            return true;
        }
        for r in &cmd.redirects {
            if r.kind == RedirKind::Out && Path::new(&r.target).exists() {
                return true;
            }
        }
    }
    false
}

pub fn confirm() -> bool {
    print!("おっと、これは元に戻せない操作かもしれません 🌸 ひと呼吸おいて、本当に実行しますか? (y/n) ");
    let _ = std::io::stdout().flush();
    // Ctrl-C や EOF はキャンセル扱い(features/13)
    match util::read_line_raw() {
        util::ReadResult::Line(ans) => matches!(ans.trim(), "y" | "Y" | "yes" | "はい"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{parse_pipeline, tokenize};

    fn cmds(line: &str) -> Vec<SimpleCmd> {
        parse_pipeline(&tokenize(line, &|_| None).unwrap()).unwrap()
    }

    #[test]
    fn rm_rf_needs_breath() {
        assert!(needs_breath(&cmds("rm -rf ./tmp")));
        assert!(needs_breath(&cmds("rm -fr x")));
        assert!(needs_breath(&cmds("rm -r -f x")));
        assert!(needs_breath(&cmds("rm --recursive --force x")));
    }

    #[test]
    fn risky_targets_need_breath() {
        assert!(needs_breath(&cmds("rm /")));
        assert!(needs_breath(&cmds("rm '*'")));
        assert!(needs_breath(&cmds("rm *")));
        assert!(needs_breath(&cmds("chmod -R 777 .")));
    }

    #[test]
    fn plain_rm_is_fine() {
        assert!(!needs_breath(&cmds("rm file.txt")));
        assert!(!needs_breath(&cmds("rm -r dir")));
        assert!(!needs_breath(&cmds("ls -rf")));
    }

    #[test]
    fn overwrite_existing_file_needs_breath() {
        let dir = std::env::temp_dir().join("ywrksh_guard_test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("exists.txt");
        let _ = std::fs::write(&file, "x");
        let line = format!("echo hi > {}", file.display());
        assert!(needs_breath(&cmds(&line)));
        let line = format!("echo hi >> {}", file.display());
        assert!(!needs_breath(&cmds(&line)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
