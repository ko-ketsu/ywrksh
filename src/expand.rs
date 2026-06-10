use std::path::Path;

pub fn has_wildcard(s: &str) -> bool {
    s.contains(['*', '?'])
}

// `*` と `?` のグロブ展開(features/12)。
// マッチしないときはパターンをそのまま返す(bash と同じ)。
pub fn glob(pattern: &str) -> Vec<String> {
    if !has_wildcard(pattern) {
        return vec![pattern.to_string()];
    }
    let absolute = pattern.starts_with('/');
    let comps: Vec<&str> = pattern.split('/').filter(|c| !c.is_empty()).collect();
    let mut paths: Vec<String> = vec![if absolute { "/".to_string() } else { String::new() }];
    for comp in &comps {
        let mut next: Vec<String> = Vec::new();
        if has_wildcard(comp) {
            for base in &paths {
                let dir = if base.is_empty() { "." } else { base.as_str() };
                if let Ok(rd) = std::fs::read_dir(dir) {
                    for entry in rd.flatten() {
                        if let Ok(name) = entry.file_name().into_string() {
                            if name.starts_with('.') && !comp.starts_with('.') {
                                continue;
                            }
                            if wild_match(comp, &name) {
                                next.push(join(base, &name));
                            }
                        }
                    }
                }
            }
        } else {
            for base in &paths {
                next.push(join(base, comp));
            }
        }
        paths = next;
    }
    let mut results: Vec<String> = paths
        .into_iter()
        .filter(|p| Path::new(p).exists())
        .collect();
    if results.is_empty() {
        return vec![pattern.to_string()];
    }
    results.sort();
    results
}

fn join(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.to_string()
    } else if base == "/" {
        format!("/{}", name)
    } else {
        format!("{}/{}", base, name)
    }
}

// `*`(0文字以上)と `?`(任意の1文字)のマッチ。バックトラックつき反復版。
fn wild_match(pat: &str, s: &str) -> bool {
    let pat: Vec<char> = pat.chars().collect();
    let s: Vec<char> = s.chars().collect();
    let (mut p, mut i) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while i < s.len() {
        if p < pat.len() && (pat[p] == '?' || pat[p] == s[i]) {
            p += 1;
            i += 1;
        } else if p < pat.len() && pat[p] == '*' {
            star = Some(p);
            mark = i;
            p += 1;
        } else if let Some(sp) = star {
            p = sp + 1;
            mark += 1;
            i = mark;
        } else {
            return false;
        }
    }
    while p < pat.len() && pat[p] == '*' {
        p += 1;
    }
    p == pat.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wild_match_basics() {
        assert!(wild_match("*.rs", "main.rs"));
        assert!(!wild_match("*.rs", "main.rc"));
        assert!(wild_match("a?c", "abc"));
        assert!(!wild_match("a?c", "ac"));
        assert!(wild_match("*", "anything"));
        assert!(wild_match("a*b*c", "axxbyyc"));
    }

    #[test]
    fn glob_matches_and_falls_back() {
        let dir = std::env::temp_dir().join("ywrksh_glob_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "").unwrap();
        std::fs::write(dir.join("b.txt"), "").unwrap();
        std::fs::write(dir.join("c.rs"), "").unwrap();
        std::fs::write(dir.join(".hidden.txt"), "").unwrap();

        let got = glob(&format!("{}/*.txt", dir.display()));
        assert_eq!(got.len(), 2, "hidden file must be skipped: {:?}", got);
        assert!(got[0].ends_with("a.txt"));
        assert!(got[1].ends_with("b.txt"));

        // マッチしないときはパターンのまま
        let pat = format!("{}/*.zip", dir.display());
        assert_eq!(glob(&pat), vec![pat.clone()]);

        // `.` 始まりのパターンは隠しファイルにマッチする
        let got = glob(&format!("{}/.h*", dir.display()));
        assert_eq!(got.len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
