use std::fs::{File, OpenOptions};
use std::process::{Command, Stdio};

use crate::parser::{RedirKind, SimpleCmd};

pub enum ExecOutcome {
    Status(i32),
    NotFound(String),
    SpawnError(String, std::io::ErrorKind),
}

pub fn run_pipeline(cmds: &[SimpleCmd]) -> ExecOutcome {
    let mut children: Vec<std::process::Child> = Vec::new();
    let mut prev_stdout: Option<std::process::ChildStdout> = None;

    for (i, cmd) in cmds.iter().enumerate() {
        let mut c = Command::new(&cmd.argv[0]);
        c.args(&cmd.argv[1..]);
        if let Some(po) = prev_stdout.take() {
            c.stdin(Stdio::from(po));
        }
        let mut stdout_redirected = false;
        for r in &cmd.redirects {
            let res = match r.kind {
                RedirKind::In => File::open(&r.target).map(|f| {
                    c.stdin(Stdio::from(f));
                }),
                RedirKind::Out => File::create(&r.target).map(|f| {
                    c.stdout(Stdio::from(f));
                    stdout_redirected = true;
                }),
                RedirKind::Append => OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&r.target)
                    .map(|f| {
                        c.stdout(Stdio::from(f));
                        stdout_redirected = true;
                    }),
            };
            if let Err(e) = res {
                for mut ch in children {
                    let _ = ch.wait();
                }
                eprintln!(
                    "『{}』が開けませんでした 🍃 場所や権限をたしかめてみてくださいね({})",
                    r.target, e
                );
                return ExecOutcome::Status(1);
            }
        }
        let is_last = i + 1 == cmds.len();
        if !is_last && !stdout_redirected {
            c.stdout(Stdio::piped());
        }
        match c.spawn() {
            Ok(mut child) => {
                prev_stdout = child.stdout.take();
                children.push(child);
            }
            Err(e) => {
                for mut ch in children {
                    let _ = ch.wait();
                }
                return match e.kind() {
                    std::io::ErrorKind::NotFound => ExecOutcome::NotFound(cmd.argv[0].clone()),
                    kind => ExecOutcome::SpawnError(cmd.argv[0].clone(), kind),
                };
            }
        }
    }

    let mut status = 0;
    for mut ch in children {
        match ch.wait() {
            Ok(st) => status = st.code().unwrap_or(130),
            Err(_) => status = 1,
        }
    }
    ExecOutcome::Status(status)
}
