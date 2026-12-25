//! Tests of the list of a process that only has its pipes: the program judged by the interpreter
//! of the filter's tests, and the list in force on a thread of this kernel.

use super::*;
use crate::seccomp::tests::{data, run};
use crate::seccomp::{calls, pass, refuse, ALLOW, ENOSYS, EPERM};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

/// The verdict on a call of this architecture.
fn judge(number: u32) -> u32 {
    let program = pass(&left()).expect("every jump fits");
    let data = data(calls::ARCHITECTURE, number, [0; 3]);
    run(&program, &data).expect("it ends in a verdict").0
}

#[test]
fn only_the_calls_of_the_list_go_on() {
    let left = left();
    for number in 0..600 {
        let wanted = match left.contains(&number) {
            true => ALLOW,
            false => refuse(EPERM),
        };
        assert_eq!(judge(number), wanted, "{number}");
    }
    let others = calls::SOCKET.iter().chain(calls::REFUSED);
    for call in others.chain([&calls::CLONE]) {
        assert_eq!(judge(*call), refuse(EPERM), "{call}");
    }
}

#[test]
fn a_call_of_another_table_is_refused() {
    let program = pass(&left()).expect("every jump fits");
    for number in left() {
        let foreign = data(calls::ARCHITECTURE ^ 1, number, [0; 3]);
        let verdict = run(&program, &foreign).map(|(verdict, _)| verdict);
        assert_eq!(verdict, Some(refuse(ENOSYS)));
    }
}

#[test]
fn a_list_too_long_for_its_jumps_is_no_program() {
    assert!(pass(&[0; 255]).is_some());
    assert!(pass(&[0; 256]).is_none());
}

/// What a thread that only has its pipes can still do.
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    heard: Vec<u8>,
    a_file: bool,
    a_socket: bool,
    an_address: bool,
    a_program: bool,
    a_thread: bool,
}

#[test]
fn text_goes_in_and_out_and_nothing_else_does() {
    // it tries to start a program: no other test may reap a child meanwhile
    let _only_one = crate::CHILDREN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut text, mut to) = std::io::pipe().expect("a pipe in");
    let (mut from, mut speech) = std::io::pipe().expect("a pipe out");
    // the list stays on the thread that takes it: a thread of its own
    let thread = std::thread::spawn(move || {
        crate::set_no_new_privileges().expect("no new privileges");
        if let Err(why) = only() {
            // a kernel (or the emulator of the ARM tests) without seccomp filters
            assert_eq!(why, Errno::ENOSYS);
            return None;
        }
        let mut heard = vec![0; 4];
        text.read_exact(&mut heard).expect("it still reads");
        speech.write_all(b"said").expect("it still writes");
        Some(Seen {
            heard,
            a_file: std::fs::File::open("/proc/self/status").is_ok(),
            a_socket: UnixStream::pair().is_ok(),
            an_address: std::net::UdpSocket::bind("127.0.0.1:0").is_ok(),
            a_program: std::process::Command::new("/bin/true").status().is_ok(),
            a_thread: std::thread::Builder::new().spawn(|| ()).is_ok(),
        })
    });
    to.write_all(b"text").expect("written");
    let Some(seen) = thread.join().expect("the thread ended") else {
        assert!(!crate::seccomp::available());
        return;
    };
    let mut said = [0; 4];
    from.read_exact(&mut said).expect("the answer");
    assert_eq!(&said, b"said");
    let wanted = Seen {
        heard: b"text".to_vec(),
        a_file: false,
        a_socket: false,
        an_address: false,
        a_program: false,
        a_thread: false,
    };
    assert_eq!(seen, wanted);
}
