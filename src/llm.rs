use std::env;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::OnceLock;
use std::time::Duration;

// Ollama 互換 API を std の TcpStream で直接叩く(features/14 第2段)。
// 新しいクレートは増やさない(CLAUDE.md 決まりごと)。

const DEFAULT_URL: &str = "http://127.0.0.1:11434";
const DEFAULT_MODEL: &str = "qwen3.5:0.8b";

fn model_name() -> String {
    env::var("YAWARAKA_LLM_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string())
}

pub fn enabled() -> bool {
    env::var("YAWARAKA_LLM").as_deref() != Ok("off")
}

fn host_port() -> String {
    let url = env::var("YAWARAKA_LLM_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
    let hp = url
        .strip_prefix("http://")
        .unwrap_or(&url)
        .trim_end_matches('/')
        .to_string();
    if hp.contains(':') {
        hp
    } else {
        format!("{}:11434", hp)
    }
}

// 接続可否は起動後はじめての判定をセッション中キャッシュする
pub fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        match host_port().to_socket_addrs().ok().and_then(|mut a| a.next()) {
            Some(addr) => TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok(),
            None => false,
        }
    })
}

// 小さいモデルでも安定するよう、few-shot の会話例 + temperature 0 で頼む。
// 素のプロンプト1発だと 0.5B クラスは幻覚コマンドを返しがち(決定ログ参照)。
const SYSTEM: &str = "あなたは日本語の依頼を1行のシェルコマンドに変換するアシスタントです。コマンドだけを出力し、説明やコードブロックは付けません。";

const SHOTS: &[(&str, &str)] = &[
    ("ディスクの空き容量を教えて", "df -h"),
    ("いま動いているプロセスを見たい", "ps aux"),
    ("report.mdという名前のファイルを探して", "find . -name report.md"),
    ("このフォルダの容量を知りたい", "du -sh ."),
    ("メモリの使用量を見たい", "free -h"),
];

pub fn translate(request: &str) -> Option<String> {
    match chat(request) {
        Ok(content) => sanitize(&content),
        Err(ChatError::ModelMissing(model)) => {
            // モデル未導入なら自動で pull してリトライ(features/14)
            println!(
                "(モデル `{}` がまだいないので、Ollama からつれてきます。初回だけ時間がかかります ☁️)",
                model
            );
            if pull(&model) {
                println!("(つれてきました 🌱)");
                chat(request).ok().and_then(|c| sanitize(&c))
            } else {
                println!(
                    "(つれてこられませんでした… `ollama pull {}` を手で試してみてください)",
                    model
                );
                None
            }
        }
        Err(ChatError::Other) => None,
    }
}

enum ChatError {
    ModelMissing(String),
    Other,
}

fn chat(request: &str) -> Result<String, ChatError> {
    let model = model_name();
    // 例文は few-shot の会話ターンではなく、1つのメッセージにまとめて渡す。
    // qwen3.5:0.8b は会話ターン形式だと最初の例(df -h)を丸写しするが、
    // インライン形式なら正答する(実機検証。決定ログ参照)
    let mut prompt = String::from(SYSTEM);
    prompt.push_str("\n\n例:\n");
    for (q, a) in SHOTS {
        prompt.push_str(&format!("依頼: {}\nコマンド: {}\n", q, a));
    }
    prompt.push_str(&format!("\n依頼: {}\nコマンド:", request));
    // thinking モデル(qwen3 系)は思考でトークンを使い切って答えが空になるので
    // think を必ず切る。非 thinking モデルに送っても害はない(実機確認済み)
    let body = format!(
        "{{\"model\":{},\"messages\":[{{\"role\":\"user\",\"content\":{}}}],\"stream\":false,\"think\":false,\"options\":{{\"temperature\":0,\"num_predict\":64}}}}",
        json_escape(&model),
        json_escape(&prompt)
    );
    let resp = http_post("/api/chat", &body, Duration::from_secs(120)).ok_or(ChatError::Other)?;
    if let Some(err) = extract_string(&resp, "error") {
        if err.contains("not found") {
            return Err(ChatError::ModelMissing(model));
        }
        return Err(ChatError::Other);
    }
    // /api/chat の応答は {"message":{"role":"assistant","content":"..."}} の形
    extract_string(&resp, "content").ok_or(ChatError::Other)
}

// HTTP/1.0 で頼むと chunked 転送が来ないので、素朴に read_to_end できる
fn http_post(path: &str, body: &str, read_timeout: Duration) -> Option<String> {
    let hp = host_port();
    let addr = hp.to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500)).ok()?;
    let _ = stream.set_read_timeout(Some(read_timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let req = format!(
        "POST {} HTTP/1.0\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        path,
        hp,
        body.len(),
        body
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).ok()?;
    let resp = String::from_utf8_lossy(&resp);
    resp.split_once("\r\n\r\n").map(|(_, b)| b.to_string())
}

// /api/pull をストリーミングで読みながら進捗を出す。Ctrl-C で中断できる。
fn pull(model: &str) -> bool {
    let body = format!("{{\"model\":{},\"stream\":true}}", json_escape(model));
    let hp = host_port();
    let Some(addr) = hp.to_socket_addrs().ok().and_then(|mut a| a.next()) else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(300)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let req = format!(
        "POST /api/pull HTTP/1.0\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        hp,
        body.len(),
        body
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut ok = false;
    let mut tail = String::new();
    let mut buf = [0u8; 8192];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                tail.push_str(&String::from_utf8_lossy(&buf[..n]));
                // コロン後の空白の有無は実装によって違うので緩く見る
                if tail.contains("\"success\"") {
                    ok = true;
                }
                if let (Some(c), Some(t)) =
                    (extract_u64(&tail, "completed"), extract_u64(&tail, "total"))
                {
                    if t > 0 {
                        print!("\r(つれてきています… {:>3}%)", c * 100 / t);
                        let _ = std::io::stdout().flush();
                    }
                }
                // 最後の行だけ残す('\n' は ASCII なので文字境界として安全)
                if let Some(pos) = tail.rfind('\n') {
                    tail.drain(..=pos);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {
                if crate::signal::take_interrupted() {
                    println!();
                    return false;
                }
            }
            Err(_) => break,
        }
    }
    println!();
    ok
}

// 最後に現れた "key":数値 を取り出す(pull の進捗用)
fn extract_u64(s: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{}\":", key);
    let idx = s.rfind(&pat)?;
    let rest = s[idx + pat.len()..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

// コードブロックや前置きが混ざっても、実行できそうなコマンド行だけを取り出す
fn sanitize(out: &str) -> Option<String> {
    for line in out.replace("```", "\n").lines() {
        let l = line.trim();
        let l = l.strip_prefix("$ ").unwrap_or(l).trim();
        if l.is_empty() || matches!(l, "sh" | "bash" | "shell" | "zsh") {
            continue;
        }
        if let Some(cmd) = validate(l) {
            return Some(cmd);
        }
    }
    None
}

// 小型モデルの実機検証で観測した「使えない出力」を弾く(features/14):
// - ywrksh が対応しない構文(&&, ;, $(), バッククォート)
// - 散文の答え(「現在の時間は、…です」)
// - プレースホルダ(`ping <hostname>`)
fn validate(l: &str) -> Option<String> {
    if l.contains("&&") || l.contains("||") || l.contains(';') || l.contains("$(") || l.contains('`')
    {
        return None;
    }
    if l.contains('。')
        || l.contains('、')
        || l.contains("です")
        || l.contains("ます")
        || l.contains("ください")
    {
        return None;
    }
    if has_placeholder(l) {
        return None;
    }
    Some(l.to_string())
}

// `<hostname>` のような <英数字> パターン。`wc -l < file` のような
// リダイレクト(< の直後が空白)は誤検出しない
fn has_placeholder(l: &str) -> bool {
    let b: Vec<char> = l.chars().collect();
    for i in 0..b.len() {
        if b[i] == '<' {
            let mut j = i + 1;
            let mut seen = false;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == '_' || b[j] == '-') {
                seen = true;
                j += 1;
            }
            if seen && j < b.len() && b[j] == '>' {
                return true;
            }
        }
    }
    false
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// 最小限の JSON 文字列フィールド抽出(serde を使わないための自前実装)
fn extract_string(json: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let idx = json.find(&pat)?;
    let rest = &json[idx + pat.len()..];
    let colon = rest.find(':')?;
    let rest = rest[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'u' => {
                    let hex: String = (0..4).filter_map(|_| chars.next()).collect();
                    if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                        if let Some(ch) = char::from_u32(cp) {
                            out.push(ch);
                        }
                    }
                }
                other => out.push(other),
            },
            _ => out.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_roundtrip() {
        let s = "say \"hi\"\nback\\slash";
        let json = format!("{{\"response\":{}}}", json_escape(s));
        assert_eq!(extract_string(&json, "response"), Some(s.to_string()));
    }

    #[test]
    fn extract_with_unicode_escape() {
        let json = r#"{"model":"m","response":"echo こん"}"#;
        assert_eq!(
            extract_string(json, "response"),
            Some("echo こん".to_string())
        );
    }

    #[test]
    fn sanitize_strips_fences_and_prompt() {
        assert_eq!(
            sanitize("```sh\ndf -h\n```"),
            Some("df -h".to_string())
        );
        assert_eq!(sanitize("$ ls -la"), Some("ls -la".to_string()));
        assert_eq!(sanitize("  \n"), None);
    }

    #[test]
    fn sanitize_rejects_unusable_output() {
        // ywrksh が解釈できない構文(実機の qwen3.5:0.8b で観測)
        assert_eq!(sanitize("cd /home/user && git log --oneline"), None);
        assert_eq!(sanitize("export env_vars=$(env)"), None);
        // 散文
        assert_eq!(sanitize("現在の時間は、日本時間です。"), None);
        // プレースホルダ
        assert_eq!(sanitize("ping <hostname>"), None);
        // 散文のあとにコマンド行があれば拾う
        assert_eq!(
            sanitize("時刻はこれで確認できます。\ndate"),
            Some("date".to_string())
        );
        // リダイレクトはプレースホルダ扱いしない
        assert_eq!(
            sanitize("wc -l < input.txt"),
            Some("wc -l < input.txt".to_string())
        );
    }

    #[test]
    fn extract_u64_takes_last_occurrence() {
        let s = r#"{"completed":10,"total":100}
{"completed":55,"total":100}"#;
        assert_eq!(extract_u64(s, "completed"), Some(55));
        assert_eq!(extract_u64(s, "total"), Some(100));
        assert_eq!(extract_u64(s, "missing"), None);
    }
}
