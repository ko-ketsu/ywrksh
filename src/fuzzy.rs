use std::collections::HashSet;
use std::env;

// 転置(隣接文字の入れ替え)を距離 1 と数える編集距離(OSA 版)。
// `sl` → `ls` のようなよくある打ち間違いを近い距離として扱うため。
pub fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        d[0][j] = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[n][m]
}

// 起動時に PATH を1回だけスキャンしてコマンド名を集める(05 のキャッシュ要件)。
pub fn scan_path() -> HashSet<String> {
    let mut set = HashSet::new();
    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for entry in rd.flatten() {
                    let is_file = entry.file_type().map(|t| !t.is_dir()).unwrap_or(false);
                    if !is_file {
                        continue;
                    }
                    if let Ok(name) = entry.file_name().into_string() {
                        set.insert(name);
                    }
                }
            }
        }
    }
    set
}

// 距離 2 以内の候補を (距離, 名前の長さ, 名前) 順で最大 3 件返す。
pub fn suggest(input: &str, pool: &[String]) -> Vec<(String, usize)> {
    let mut v: Vec<(String, usize)> = pool
        .iter()
        .filter(|c| !c.is_empty() && c.as_str() != input)
        .map(|c| (c.clone(), distance(input, c)))
        .filter(|(_, d)| *d <= 2)
        .collect();
    v.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then(a.0.len().cmp(&b.0.len()))
            .then(a.0.cmp(&b.0))
    });
    v.dedup_by(|a, b| a.0 == b.0);
    v.truncate(3);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transposition_is_one() {
        assert_eq!(distance("sl", "ls"), 1);
    }

    #[test]
    fn substitution_and_insertion() {
        assert_eq!(distance("gerp", "grep"), 1);
        assert_eq!(distance("car", "cargo"), 2);
        assert_eq!(distance("ls", "ls"), 0);
    }

    #[test]
    fn suggest_finds_close_commands() {
        let pool = vec!["ls".to_string(), "grep".to_string(), "cargo".to_string()];
        let s = suggest("sl", &pool);
        assert_eq!(s[0].0, "ls");
        assert_eq!(s[0].1, 1);
    }

    #[test]
    fn suggest_ignores_far_commands() {
        let pool = vec!["abcdefg".to_string()];
        assert!(suggest("ls", &pool).is_empty());
    }
}
