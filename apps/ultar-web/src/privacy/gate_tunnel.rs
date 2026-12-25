//! A connection that runs through the gate: what the engine and the site say, both ways.

use super::turns::Turn;
use super::{tracing, STACK};
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;

/// Bytes copied at a time (fewer system calls on the slow CPU of the box).
const CHUNK: usize = 64 * 1024;

/// Copies both ways. Either end closing ends the connection: the engine closing its side ends
/// the tunnel at once (else a site keeping an idle HTTP/2 connection open held two threads and
/// a place of [`super::MAX_CONNECTIONS`] for minutes, until new connections were refused).
/// `turn` watches a tunnel to a device of the home network.
pub(super) fn splice(
    client: TcpStream,
    site: TcpStream,
    turn: Option<Turn>,
) -> io::Result<(Flow, Flow)> {
    let turn = turn.map(Arc::new);
    let engine = turn.clone();
    let (mut client_in, mut site_out) = (client.try_clone()?, site.try_clone()?);
    let up = std::thread::Builder::new()
        .name("gate-up".into())
        .stack_size(STACK)
        .spawn(move || {
            let turn = engine.as_deref().map(Said::Engine);
            let sent = pump(&mut client_in, &mut site_out, turn);
            let _ = site_out.shutdown(Shutdown::Both);
            sent
        })?;
    let (mut site_in, mut client_out) = (site, client);
    let turn = turn.as_deref().map(Said::Device);
    let down = pump(&mut site_in, &mut client_out, turn);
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

/// Copies until the end or an error.
fn pump(from: &mut TcpStream, to: &mut TcpStream, turn: Option<Said<'_>>) -> Flow {
    let mut buf = vec![0u8; CHUNK];
    let mut flow = Flow::default();
    let start = std::time::Instant::now();
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => return flow,
            Ok(n) => n,
            Err(e) => match (e.kind(), turn) {
                // a signal is no end of the connection
                (io::ErrorKind::Interrupted, _) => continue,
                // (only a tunnel that waits for its turn has a limit of time)
                (
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut,
                    Some(Said::Device(turn)),
                ) => {
                    turn.waits();
                    continue;
                }
                _ => return flow,
            },
        };
        match turn {
            Some(Said::Engine(turn)) => turn.asks(&buf[..n]),
            Some(Said::Device(turn)) => turn.hears(),
            None => {}
        }
        if tracing() && flow.first.len() < 6 {
            flow.first.push((start.elapsed().as_millis(), n));
        }
        if to.write_all(&buf[..n]).is_err() {
            return flow;
        }
        flow.bytes += n as u64;
    }
}
