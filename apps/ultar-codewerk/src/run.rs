//! Running a program of the toolchain (or a test the toolchain built) with a time limit, a
//! cleared environment and capped output. A program that outlives its limit is killed.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Most bytes kept of each output stream.
pub const MAX_OUTPUT: usize = 512 * 1024;

/// How a program ended.
#[derive(Debug, Default)]
pub struct Ran {
    /// Its exit code (`None`: killed by a signal or by the time limit).
    pub code: Option<i32>,
    /// The time limit passed and it was killed.
    pub timed_out: bool,
    /// What it wrote to its standard output (at most [`MAX_OUTPUT`]).
    pub stdout: String,
    /// What it wrote to its error output (the same).
    pub stderr: String,
}

impl Ran {
    /// Whether it ended by itself with 0.
    pub fn passed(&self) -> bool {
        self.code == Some(0) && !self.timed_out
    }
}

fn drain(mut from: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buf = [0u8; 8192];
        while let Ok(n) = from.read(&mut buf) {
            if n == 0 {
                break;
            }
            let room = MAX_OUTPUT.saturating_sub(kept.len());
            kept.extend_from_slice(&buf[..n.min(room)]);
        }
        String::from_utf8_lossy(&kept).into_owned()
    })
}

fn wait(child: &mut Child, limit: Duration) -> (Option<std::process::ExitStatus>, bool) {
    let until = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return (Some(status), false),
            Ok(None) if Instant::now() >= until => {
                let _ = child.kill();
                return (child.wait().ok(), true);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return (None, false),
        }
    }
}

/// Runs `command` (its environment is the caller's to set; standard input is empty) for at
/// most `limit`.
pub fn run(mut command: Command, limit: Duration) -> std::io::Result<Ran> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let out = child.stdout.take().map(drain);
    let err = child.stderr.take().map(drain);
    let (status, timed_out) = wait(&mut child, limit);
    let join = |h: Option<std::thread::JoinHandle<String>>| {
        h.and_then(|h| h.join().ok()).unwrap_or_default()
    };
    Ok(Ran {
        code: status.and_then(|s| s.code()),
        timed_out,
        stdout: join(out),
        stderr: join(err),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_and_code_come_back() {
        let mut c = Command::new("sh");
        c.args(["-c", "echo out; echo err >&2; exit 3"]);
        let r = run(c, Duration::from_secs(10)).unwrap();
        assert_eq!(
            (r.code, r.stdout.trim(), r.stderr.trim()),
            (Some(3), "out", "err")
        );
    }

    #[test]
    fn a_program_past_its_limit_is_killed() {
        let mut c = Command::new("sleep");
        c.arg("30");
        let t = Instant::now();
        let r = run(c, Duration::from_millis(300)).unwrap();
        assert!(r.timed_out && !r.passed() && t.elapsed() < Duration::from_secs(10));
    }
}
