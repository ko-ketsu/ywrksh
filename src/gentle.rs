use crate::parser::ParseError;

pub fn not_found(cmd: &str) {
    eprintln!(
        "『{}』というコマンドは見つかりませんでした 🍵 打ち間違いがないか、ゆっくり確認してみてくださいね",
        cmd
    );
}

pub fn permission_denied(cmd: &str) {
    eprintln!(
        "『{}』を実行する権限がないみたいです。`chmod +x {}` で実行権限をつけると動くかもしれません",
        cmd, cmd
    );
}

pub fn nl_not_understood(line: &str) {
    eprintln!("『{}』を、うまく汲み取れませんでした 🍵", line);
    eprintln!("「〜の中身を見たい」「〜に行きたい」「〜を探して」のような言い方だと汲み取れます。");
    eprintln!("(Ollama などのローカル LLM が動いていれば、もっと自由な言い方もできます)");
}

pub fn parse_error(e: &ParseError) {
    match e {
        ParseError::UnclosedQuote => {
            eprintln!("クォートが閉じられていないようです。`'` か `\"` をもう一つ足してあげてください");
        }
        ParseError::MissingRedirectTarget(op) => {
            eprintln!(
                "リダイレクトの行き先が書かれていないようです。`{} ファイル名` のように続けてみてください",
                op
            );
        }
        ParseError::EmptyPipelineSegment => {
            eprintln!("`|` や `>` のまわりにコマンドが見当たりませんでした。`コマンド | コマンド` の形でためしてみてくださいね");
        }
    }
}
