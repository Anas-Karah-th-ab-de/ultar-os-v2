//! A connection that runs through the gate: what the engine and the site say, both ways.

use super::once::{Body, Head};
use super::turns::Turn;
use super::{tracing, STACK};
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;

/// Bytes copied at a time (fewer system calls on the slow CPU of the box).
const CHUNK: usize = 64 * 1024;

/// Copies a tunnel both ways; `turn` watches one to a device of the home network.
pub(super) fn splice(
    client: TcpStream,
    site: TcpStream,
    turn: Option<Turn>,
) -> io::Result<(Flow, Flow)> {
    let turn = turn.map(Arc::new);
    let engine = turn.clone();
    both(
        client,
        site,
        move |from, to| pump(from, to, engine.as_deref().map(Said::Engine)),
        move |from, to| pump(from, to, turn.as_deref().map(Said::Device)),
    )
}

/// Copies one request whose head is through: `body`, whose first bytes are among `rest`, and the
/// answer. Nothing else gets through: what the engine sends behind it ends the connection.
pub(super) fn once(
    client: TcpStream,
    site: TcpStream,
    mut body: Body,
    rest: Vec<u8>,
) -> io::Result<(Flow, Flow)> {
    let request = move |from: &mut TcpStream, to: &mut TcpStream| {
        let mut send = move |bytes: &[u8], to: &mut TcpStream| {
            let of_it = body.take(bytes);
            to.write_all(&bytes[..of_it])?;
            match of_it == bytes.len() {
                true => Ok(()),
                false => Err(io::Error::from(io::ErrorKind::InvalidData)),
            }
        };
        match send(&rest, to) {
            Ok(()) => copy(from, to, send, || false),
            Err(_) => Flow::default(),
        }
    };
    let answer = |from: &mut TcpStream, to: &mut TcpStream| {
        let mut head = Head::default();
        let send = |bytes: &[u8], to: &mut TcpStream| to.write_all(&head.pass(bytes));
        let flow = copy(from, to, send, || false);
        let _ = to.write_all(&head.rest());
        flow
    };
    both(client, site, request, answer)
}

/// Runs `up` (from the engine to the site) and `down` side by side. Either end closing ends the
/// connection: the engine closing its side ends it at once (else a site keeping an idle HTTP/2
/// connection open held two threads and a place of [`super::MAX_CONNECTIONS`] for minutes, until
/// new connections were refused).
fn both(
    client: TcpStream,
    site: TcpStream,
    up: impl FnOnce(&mut TcpStream, &mut TcpStream) -> Flow + Send + 'static,
    down: impl FnOnce(&mut TcpStream, &mut TcpStream) -> Flow,
) -> io::Result<(Flow, Flow)> {
    let (mut client_in, mut site_out) = (client.try_clone()?, site.try_clone()?);
    let up = std::thread::Builder::new()
        .name("gate-up".into())
        .stack_size(STACK)
        .spawn(move || {
            let sent = up(&mut client_in, &mut site_out);
            let _ = site_out.shutdown(Shutdown::Both);
            sent
        })?;
    let (mut site_in, mut client_out) = (site, client);
    let down = down(&mut site_in, &mut client_out);
    let _ = client_out.shutdown(Shutdown::Both);
    let _ = site_in.shutdown(Shutdown::Both);
    let up = up.join().unwrap_or_default();
    Ok((up, down))
}

/// What one direction carried: bytes, and (for the trace) the first reads with their time.
#[derive(Default)]
pub(super) struct Flow {
    bytes: u64,
    first: Vec<(u128, usize)>,
}

impl std::fmt::Display for Flow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.bytes)?;
        for (ms, n) in &self.first {
            write!(f, " {n}@{ms}")?;
        }
        Ok(())
    }
}

/// Whose words a direction carries, and what they mean for the turn of the tunnel.
#[derive(Clone, Copy)]
enum Said<'a> {
    Engine(&'a Turn),
    Device(&'a Turn),
}

/// Copies a direction of a tunnel until the end or an error.
fn pump(from: &mut TcpStream, to: &mut TcpStream, turn: Option<Said<'_>>) -> Flow {
    let send = |bytes: &[u8], to: &mut TcpStream| {
        match turn {
            Some(Said::Engine(turn)) => turn.asks(bytes),
            Some(Said::Device(turn)) => turn.hears(),
            None => {}
        }
        to.write_all(bytes)
    };
    copy(from, to, send, || match turn {
        Some(Said::Device(turn)) => {
            turn.waits();
            true
        }
        _ => false,
    })
}

/// Reads until the end or an error, and has `send` write what came. `quiet` says whether to go on
/// when nothing came for a while (only a tunnel that waits for its turn has a limit of time).
fn copy(
    from: &mut TcpStream,
    to: &mut TcpStream,
    mut send: impl FnMut(&[u8], &mut TcpStream) -> io::Result<()>,
    quiet: impl Fn() -> bool,
) -> Flow {
    let mut buf = vec![0u8; CHUNK];
    let mut flow = Flow::default();
    let start = std::time::Instant::now();
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => return flow,
            Ok(n) => n,
            Err(e) => match e.kind() {
                // a signal is no end of the connection
                io::ErrorKind::Interrupted => continue,
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut if quiet() => continue,
                _ => return flow,
            },
        };
        if tracing() && flow.first.len() < 6 {
            flow.first.push((start.elapsed().as_millis(), n));
        }
        if send(&buf[..n], to).is_err() {
            return flow;
        }
        flow.bytes += n as u64;
    }
}
