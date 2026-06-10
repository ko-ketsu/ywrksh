use crate::{expand, util};

#[derive(Debug, PartialEq)]
pub enum ParseError {
    UnclosedQuote,
    MissingRedirectTarget(&'static str),
    EmptyPipelineSegment,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub text: String,
    pub quoted: bool,
    pub op: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RedirKind {
    Out,
    Append,
    In,
}

#[derive(Debug, Clone)]
pub struct Redirect {
    pub kind: RedirKind,
    pub target: String,
}

#[derive(Debug, Clone, Default)]
pub struct SimpleCmd {
    pub argv: Vec<String>,
    pub redirects: Vec<Redirect>,
    // クォートなしの `*` 単体が打たれた事実。グロブ展開後もガード(06)が見られるように残す
    pub bare_star: bool,
}

// `$NAME` / `${NAME}` / `$?` の展開(features/12)。
// 変数名に続かない `$` はそのまま文字として返す。
fn expand_var(
    chars: &mut std::iter::Peekable<std::str::Chars>,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> String {
    match chars.peek().copied() {
        Some('?') => {
            chars.next();
            lookup("?").unwrap_or_default()
        }
        Some('{') => {
            chars.next();
            let mut name = String::new();
            let mut closed = false;
            for c in chars.by_ref() {
                if c == '}' {
                    closed = true;
                    break;
                }
                name.push(c);
            }
            if closed {
                lookup(&name).unwrap_or_default()
            } else {
                format!("${{{}", name)
            }
        }
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {
            let mut name = String::new();
            while let Some(&c2) = chars.peek() {
                if c2.is_ascii_alphanumeric() || c2 == '_' {
                    name.push(c2);
                    chars.next();
                } else {
                    break;
                }
            }
            lookup(&name).unwrap_or_default()
        }
        _ => "$".to_string(),
    }
}

pub fn tokenize(
    line: &str,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<Token>, ParseError> {
    fn flush(tokens: &mut Vec<Token>, cur: &mut String, quoted: &mut bool, has_word: &mut bool) {
        if *has_word {
            tokens.push(Token {
                text: std::mem::take(cur),
                quoted: *quoted,
                op: false,
            });
        }
        *quoted = false;
        *has_word = false;
    }

    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has_word = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            // シングルクォート内は展開しない
            '\'' => {
                quoted = true;
                has_word = true;
                let mut closed = false;
                for c2 in chars.by_ref() {
                    if c2 == '\'' {
                        closed = true;
                        break;
                    }
                    cur.push(c2);
                }
                if !closed {
                    return Err(ParseError::UnclosedQuote);
                }
            }
            // ダブルクォート内は $ だけ展開する
            '"' => {
                quoted = true;
                has_word = true;
                let mut closed = false;
                while let Some(c2) = chars.next() {
                    if c2 == '"' {
                        closed = true;
                        break;
                    }
                    if c2 == '$' {
                        let val = expand_var(&mut chars, lookup);
                        cur.push_str(&val);
                    } else {
                        cur.push(c2);
                    }
                }
                if !closed {
                    return Err(ParseError::UnclosedQuote);
                }
            }
            // 未定義変数だけの単語は引数ごと落とす(has_word を立てない)
            '$' => {
                let val = expand_var(&mut chars, lookup);
                if !val.is_empty() {
                    cur.push_str(&val);
                    has_word = true;
                }
            }
            '|' | '<' => {
                flush(&mut tokens, &mut cur, &mut quoted, &mut has_word);
                tokens.push(Token {
                    text: c.to_string(),
                    quoted: false,
                    op: true,
                });
            }
            '>' => {
                flush(&mut tokens, &mut cur, &mut quoted, &mut has_word);
                let text = if chars.peek() == Some(&'>') {
                    chars.next();
                    ">>".to_string()
                } else {
                    ">".to_string()
                };
                tokens.push(Token {
                    text,
                    quoted: false,
                    op: true,
                });
            }
            c if c.is_whitespace() => flush(&mut tokens, &mut cur, &mut quoted, &mut has_word),
            _ => {
                cur.push(c);
                has_word = true;
            }
        }
    }
    flush(&mut tokens, &mut cur, &mut quoted, &mut has_word);
    Ok(tokens)
}

pub fn parse_pipeline(tokens: &[Token]) -> Result<Vec<SimpleCmd>, ParseError> {
    let mut cmds = vec![SimpleCmd::default()];
    let mut i = 0;
    while i < tokens.len() {
        let t = &tokens[i];
        if t.op && t.text == "|" {
            if cmds.last().map(|c| c.argv.is_empty()).unwrap_or(true) {
                return Err(ParseError::EmptyPipelineSegment);
            }
            cmds.push(SimpleCmd::default());
        } else if t.op {
            let (kind, opname) = match t.text.as_str() {
                ">" => (RedirKind::Out, ">"),
                ">>" => (RedirKind::Append, ">>"),
                _ => (RedirKind::In, "<"),
            };
            match tokens.get(i + 1) {
                Some(t2) if !t2.op => {
                    let target = if t2.quoted {
                        t2.text.clone()
                    } else {
                        util::expand_tilde(&t2.text)
                    };
                    if let Some(cmd) = cmds.last_mut() {
                        cmd.redirects.push(Redirect { kind, target });
                    }
                    i += 1;
                }
                _ => return Err(ParseError::MissingRedirectTarget(opname)),
            }
        } else if let Some(cmd) = cmds.last_mut() {
            if t.quoted {
                cmd.argv.push(t.text.clone());
            } else {
                if t.text == "*" {
                    cmd.bare_star = true;
                }
                let text = util::expand_tilde(&t.text);
                if expand::has_wildcard(&text) {
                    cmd.argv.extend(expand::glob(&text));
                } else {
                    cmd.argv.push(text);
                }
            }
        }
        i += 1;
    }
    if cmds.iter().any(|c| c.argv.is_empty()) {
        return Err(ParseError::EmptyPipelineSegment);
    }
    Ok(cmds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_vars(_: &str) -> Option<String> {
        None
    }

    fn texts(tokens: &[Token]) -> Vec<&str> {
        tokens.iter().map(|t| t.text.as_str()).collect()
    }

    #[test]
    fn tokenize_basic() {
        let t = tokenize("ls -la /tmp", &no_vars).unwrap();
        assert_eq!(texts(&t), vec!["ls", "-la", "/tmp"]);
    }

    #[test]
    fn tokenize_quotes() {
        let t = tokenize("echo \"hello world\" 'a b'", &no_vars).unwrap();
        assert_eq!(texts(&t), vec!["echo", "hello world", "a b"]);
        assert!(t[1].quoted);
    }

    #[test]
    fn tokenize_mixed_quote_word() {
        let t = tokenize("alias ll='ls -la'", &no_vars).unwrap();
        assert_eq!(texts(&t), vec!["alias", "ll=ls -la"]);
    }

    #[test]
    fn tokenize_unclosed_quote() {
        assert_eq!(
            tokenize("echo 'oops", &no_vars).unwrap_err(),
            ParseError::UnclosedQuote
        );
    }

    #[test]
    fn tokenize_ops_without_spaces() {
        let t = tokenize("a|b>c", &no_vars).unwrap();
        assert_eq!(texts(&t), vec!["a", "|", "b", ">", "c"]);
        assert!(t[1].op && t[3].op);
    }

    #[test]
    fn quoted_pipe_is_not_op() {
        let t = tokenize("echo \"a | b\"", &no_vars).unwrap();
        assert_eq!(texts(&t), vec!["echo", "a | b"]);
        assert!(!t[1].op);
    }

    #[test]
    fn var_expansion() {
        let lk = |n: &str| match n {
            "FOO" => Some("bar".to_string()),
            "?" => Some("0".to_string()),
            _ => None,
        };
        let t = tokenize("echo $FOO ${FOO} $? '$FOO' \"$FOO!\"", &lk).unwrap();
        assert_eq!(texts(&t), vec!["echo", "bar", "bar", "0", "$FOO", "bar!"]);
    }

    #[test]
    fn unset_var_drops_word_but_quoted_stays() {
        let t = tokenize("echo $NOPE end", &no_vars).unwrap();
        assert_eq!(texts(&t), vec!["echo", "end"]);
        let t = tokenize("echo \"$NOPE\" end", &no_vars).unwrap();
        assert_eq!(texts(&t), vec!["echo", "", "end"]);
    }

    #[test]
    fn dollar_without_name_is_literal() {
        let lk = |_: &str| Some("X".to_string());
        let t = tokenize("echo $ $1 a$b", &lk).unwrap();
        assert_eq!(texts(&t), vec!["echo", "$", "$1", "aX"]);
    }

    #[test]
    fn parse_pipeline_with_redirects() {
        let t = tokenize("ls | grep src >> out.txt", &no_vars).unwrap();
        let cmds = parse_pipeline(&t).unwrap();
        assert_eq!(cmds.len(), 2);
        assert_eq!(cmds[0].argv, vec!["ls"]);
        assert_eq!(cmds[1].argv, vec!["grep", "src"]);
        assert_eq!(cmds[1].redirects[0].kind, RedirKind::Append);
        assert_eq!(cmds[1].redirects[0].target, "out.txt");
    }

    #[test]
    fn parse_missing_redirect_target() {
        let t = tokenize("echo hi >", &no_vars).unwrap();
        assert_eq!(
            parse_pipeline(&t).unwrap_err(),
            ParseError::MissingRedirectTarget(">")
        );
    }

    #[test]
    fn parse_empty_pipeline_segment() {
        let t = tokenize("| ls", &no_vars).unwrap();
        assert_eq!(
            parse_pipeline(&t).unwrap_err(),
            ParseError::EmptyPipelineSegment
        );
    }

    #[test]
    fn bare_star_is_flagged_but_quoted_star_is_not_globbed() {
        let t = tokenize("rm *", &no_vars).unwrap();
        let cmds = parse_pipeline(&t).unwrap();
        assert!(cmds[0].bare_star);

        let t = tokenize("echo '*'", &no_vars).unwrap();
        let cmds = parse_pipeline(&t).unwrap();
        assert!(!cmds[0].bare_star);
        assert_eq!(cmds[0].argv, vec!["echo", "*"]);
    }
}
