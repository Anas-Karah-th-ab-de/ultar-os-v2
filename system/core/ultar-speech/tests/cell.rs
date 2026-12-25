//! The cell from outside and from within: this program starts itself again as the cell, looks what
//! is left to it, and becomes another program – as `ultar-reader` and `ultar-voiced` do.
//!
//! With `ULTAR_ESPEAK=<program>` the real speech output speaks in it too, in each language of the
//! image (`tools/sprachausgabe/pruefe.sh`).

use std::io::{Read, Write};
use std::process::{Command, ExitCode, Output, Stdio};

/// First argument of the look around from within.
const INSIDE: &str = "--inside";

fn main() -> ExitCode {
    // what a service does first
    if let Some(code) = ultar_speech::cell::enter() {
        return code;
    }
    if std::env::args().nth(1).as_deref() == Some(INSIDE) {
        return inside();
    }
    from_within();
    a_program_of_no_name_and_one_that_is_not_there();
    a_program_with_libraries_does_not_come_up();
    match std::env::var("ULTAR_ESPEAK") {
        Ok(program) => the_real_program_speaks(&program),
        Err(_) => println!("cell: ULTAR_ESPEAK is not set, the real program was not heard"),
    }
    println!("cell: ok");
    ExitCode::SUCCESS
}

/// Starts this program with `args`, writes `text` into it and waits.
fn run(args: &[&str], text: &[u8]) -> Output {
    let own = std::env::current_exe().expect("own path");
    let mut child = Command::new(own)
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("started");
    let mut stdin = child.stdin.take().expect("a pipe");
    let _ = stdin.write_all(text);
    drop(stdin);
    child.wait_with_output().expect("ended")
}

/// Within the cell: one letter for everything that still works.
fn inside() -> ExitCode {
    let program = std::env::current_exe().expect("own path");
    if ultar_speech::cell::confine().is_err() {
        return ExitCode::from(3);
    }
    let mut left = String::new();
    let mut note = |works: bool, what: &str| left.push_str(if works { what } else { "-" });
    let mut heard = String::new();
    note(std::io::stdin().read_to_string(&mut heard).is_ok(), "read ");
    note(std::fs::File::open("/etc/passwd").is_ok(), "open ");
    note(std::fs::File::open("/proc/self/environ").is_ok(), "proc ");
    let written = std::fs::write("/tmp/ultar-speech-cell", b"x");
    note(written.is_ok(), "write ");
    note(std::fs::read_dir("/").is_ok(), "folder ");
    let pair = std::os::unix::net::UnixStream::pair();
    note(pair.is_ok(), "socket ");
    let address = std::net::TcpListener::bind("127.0.0.1:0");
    note(address.is_ok(), "address ");
    note(Command::new(&program).status().is_ok(), "program ");
    let thread = std::thread::Builder::new().spawn(|| ());
    note(thread.is_ok(), "thread ");
    let _ = write!(std::io::stdout(), "{heard}|{left}");
    ExitCode::SUCCESS
}

fn from_within() {
    let output = run(&[INSIDE], b"text");
    assert!(output.status.success(), "{output:?}");
    let seen = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(seen, "text|read --------", "what is left to it");
    assert!(!std::path::Path::new("/tmp/ultar-speech-cell").exists());
}

fn a_program_of_no_name_and_one_that_is_not_there() {
    assert_eq!(run(&["--speech-cell"], b"").status.code(), Some(2));
    let nobody = ["--speech-cell", "/nonexistent/espeak-ng", "-v", "de"];
    assert_eq!(run(&nobody, b"").status.code(), Some(4));
}

/// `/bin/sh` starts under the list and ends at once: its loader can open no library.
fn a_program_with_libraries_does_not_come_up() {
    let output = run(&["--speech-cell", "/bin/sh", "-c", "echo up"], b"");
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"", "it said something");
}

fn the_real_program_speaks(program: &str) {
    // half a second at 22050 samples a second, two bytes each
    const HALF_A_SECOND: usize = 22_050;
    let words = [
        ("de", "Guten Tag, dies ist Ultar\n"),
        ("en-us", "Good morning, this is Ultar\n"),
        ("ar", "مرحبا بك في نظام أولتار\n"),
    ];
    for (voice, text) in words {
        let args = ["--speech-cell", program, "-v", voice, "--stdout", "--stdin"];
        let output = run(&args, text.as_bytes());
        assert!(output.status.success(), "{voice}: {:?}", output.status);
        let loud = output.stdout.chunks_exact(2).skip(22);
        let loud = loud.filter(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs() > 500);
        let loud = loud.count() * 2;
        assert!(output.stdout.starts_with(b"RIFF"), "{voice}");
        assert!(loud > HALF_A_SECOND / 4, "{voice}: {loud} loud bytes");
        println!("cell: {voice} speaks, {} bytes", output.stdout.len());
    }
}
