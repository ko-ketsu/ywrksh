use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn quiet() -> bool {
    env::var("YAWARAKA_QUIET").as_deref() == Ok("1")
}

pub fn plain() -> bool {
    env::var("YAWARAKA_PLAIN").as_deref() == Ok("1")
}

pub fn guard_off() -> bool {
    env::var("YAWARAKA_GUARD").as_deref() == Ok("off")
}

pub fn rand_index(len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    nanos as usize % len
}

// std だけではローカル時刻が取れないため `date +%H` を呼ぶ。失敗時は UTC で代用する。
pub fn local_hour() -> u32 {
    if let Ok(out) = Command::new("date").arg("+%H").output() {
        if out.status.success() {
            if let Ok(s) = String::from_utf8(out.stdout) {
                if let Ok(h) = s.trim().parse::<u32>() {
                    return h % 24;
                }
            }
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    ((secs / 3600) % 24) as u32
}

pub fn expand_tilde(s: &str) -> String {
    if s == "~" {
        return home_dir().to_string_lossy().into_owned();
    }
    if let Some(rest) = s.strip_prefix("~/") {
        return home_dir().join(rest).to_string_lossy().into_owned();
    }
    s.to_string()
}

pub fn display_dir() -> String {
    let cwd = env::current_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| String::from("?"));
    let home = home_dir().to_string_lossy().into_owned();
    if cwd == home {
        return String::from("~");
    }
    if let Some(rest) = cwd.strip_prefix(&format!("{}/", home)) {
        return format!("~/{}", rest);
    }
    cwd
}

pub enum ReadResult {
    Line(String),
    Eof,
    Interrupted,
}

// std の read_line は EINTR を握りつぶして読み直してしまうため、
// libc::read を直接使って Ctrl-C(SIGINT)による中断を区別する(features/13)。
pub fn read_line_raw() -> ReadResult {
    let mut buf: Vec<u8> = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let n = unsafe { libc::read(0, byte.as_mut_ptr() as *mut libc::c_void, 1) };
        match n {
            1 => {
                if byte[0] == b'\n' {
                    break;
                }
                buf.push(byte[0]);
            }
            0 => {
                if buf.is_empty() {
                    return ReadResult::Eof;
                }
                break;
            }
            _ => {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    if crate::signal::take_interrupted() {
                        return ReadResult::Interrupted;
                    }
                    continue;
                }
                return ReadResult::Eof;
            }
        }
    }
    let s = String::from_utf8_lossy(&buf);
    ReadResult::Line(s.trim_end_matches('\r').to_string())
}
