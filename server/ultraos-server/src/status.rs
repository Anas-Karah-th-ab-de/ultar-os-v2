//! The operator's view of the running server (OFFEN-PLAN 7.9): `ultraos-server admin status`
//! asks it, `deploy/ultraos-wache` calls that from a timer.
//!
//! It has a listener of its own (`ULTRAOS_STATUS_BIND`) that takes loopback addresses only, so
//! the reverse proxy cannot pass a request from outside on to it. `GET /` answers with numbers – no
//! client, no account, no path – and with the names of what needs attention ([`Problem`]); the
//! status code is 200 when there is nothing, 503 otherwise.

use crate::counters::Tally;
use crate::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Below this many free bytes the disk counts as full.
const DISK_LEAST: u64 = 5 * 1024 * 1024 * 1024;
/// Failed answers in five minutes that need attention, and their least share (in percent).
const FAILED: (u64, u64) = (5, 1);
/// Refused answers (429) in five minutes that need attention, and their least share (in percent).
const LIMITED: (u64, u64) = (200, 20);
/// Open connections that need attention, in percent of the bound.
const CONNECTIONS_PERCENT: usize = 80;
/// How long the command waits for the server.
const WAIT: Duration = Duration::from_secs(10);

/// What needs attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// The database does not answer.
    Database,
    /// Less than a tenth or less than 5 GiB of the disk is free.
    Disk,
    /// Many requests of the last five minutes failed (5xx).
    Failing,
    /// Many requests of the last five minutes were over a limit (429).
    Limiting,
    /// Nearly as many connections are open as may be.
    Connections,
}

impl Problem {
    /// The message key of the text ([`crate::msg`]).
    pub fn message_key(self) -> &'static str {
        match self {
            Problem::Database => "status.problem.database",
            Problem::Disk => "status.problem.disk",
            Problem::Failing => "status.problem.failing",
            Problem::Limiting => "status.problem.limiting",
            Problem::Connections => "status.problem.connections",
        }
    }
}

/// Room on the disk of the file store and the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disk {
    /// Free bytes.
    pub free: u64,
    /// All bytes.
    pub total: u64,
}

/// What `GET /` says.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    /// What needs attention; empty: nothing.
    pub problems: Vec<Problem>,
    /// Version of the server.
    pub version: String,
    /// Seconds since the start.
    pub uptime: u64,
    /// Answers since the start.
    pub total: Tally,
    /// Answers of the last five minutes.
    pub lately: Tally,
    /// Open connections, and how many may be open.
    pub connections: (usize, usize),
    /// Transfers that run now.
    pub transfers: usize,
    /// WebSockets that are open now.
    pub sockets: usize,
    /// Room on the disk; `None`: not known.
    pub disk: Option<Disk>,
}

/// Room on the disk that holds `path` (or its nearest folder that exists).
pub fn disk(path: &Path) -> Option<Disk> {
    let there = path.ancestors().find(|p| p.exists())?;
    let room = rustix::fs::statvfs(there).ok()?;
    Some(Disk {
        free: room.f_bavail.saturating_mul(room.f_frsize),
        total: room.f_blocks.saturating_mul(room.f_frsize),
    })
}

/// `part` of `all` reaches `(least, percent)`.
fn reaches(part: u64, all: u64, (least, percent): (u64, u64)) -> bool {
    part >= least && part.saturating_mul(100) >= all.saturating_mul(percent)
}

impl Report {
    /// The names of what needs attention.
    fn judge(&self, database: bool) -> Vec<Problem> {
        let (open, most) = self.connections;
        let full = |d: Disk| d.free < DISK_LEAST || d.free < d.total / 10;
        let (all, failed) = (self.lately.answers, self.lately.failed);
        [
            (!database, Problem::Database),
            (self.disk.is_some_and(full), Problem::Disk),
            (reaches(failed, all, FAILED), Problem::Failing),
            (
                reaches(self.lately.limited, all, LIMITED),
                Problem::Limiting,
            ),
            (
                open * 100 >= most * CONNECTIONS_PERCENT,
                Problem::Connections,
            ),
        ]
        .into_iter()
        .filter_map(|(is, problem)| is.then_some(problem))
        .collect()
    }
}

/// How the server is now.
pub fn report(st: &AppState) -> Report {
    let count = "SELECT COUNT(*) FROM accounts";
    let answers = st
        .db
        .lock()
        .query_row(count, [], |r| r.get::<_, i64>(0))
        .is_ok();
    let (total, lately) = st.load.counters.read();
    let (transfers, sockets) = st.load.running();
    let mut report = Report {
        problems: Vec::new(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        uptime: st.load.counters.uptime_secs(),
        total,
        lately,
        connections: (st.load.conns.len(), st.load.conns.most()),
        transfers,
        sockets,
        disk: disk(st.files.dir()),
    };
    report.problems = report.judge(answers);
    report
}

async fn status(State(st): State<Arc<AppState>>) -> (StatusCode, Json<Report>) {
    let report = report(&st);
    let code = if report.problems.is_empty() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (code, Json(report))
}

/// The address of the status listener; only loopback addresses are taken.
pub fn parse_bind(text: &str) -> Option<SocketAddr> {
    let addr: SocketAddr = text.trim().parse().ok()?;
    addr.ip().is_loopback().then_some(addr)
}

/// Serves `GET /` on an already bound listener for as long as the process runs.
pub async fn serve(listener: tokio::net::TcpListener, st: Arc<AppState>) -> std::io::Result<()> {
    let app = Router::new().route("/", get(status)).with_state(st);
    axum::serve(listener, app).await
}

/// Asks the server that listens at `addr` (the command `admin status`).
pub fn ask(addr: SocketAddr) -> std::io::Result<Report> {
    let mut stream = TcpStream::connect_timeout(&addr, WAIT)?;
    stream.set_read_timeout(Some(WAIT))?;
    let ask = format!("GET / HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(ask.as_bytes())?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    let body = answer.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    serde_json::from_str(body).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    fn quiet() -> Report {
        Report {
            problems: Vec::new(),
            version: String::new(),
            uptime: 1,
            total: Tally::default(),
            lately: Tally::default(),
            connections: (79, 100),
            transfers: 0,
            sockets: 0,
            disk: Some(Disk {
                free: 20 * GIB,
                total: 100 * GIB,
            }),
        }
    }

    #[test]
    fn a_quiet_server_has_no_problem() {
        assert_eq!(quiet().judge(true), []);
        let mut unknown = quiet();
        unknown.disk = None;
        assert_eq!(unknown.judge(true), []);
    }

    #[test]
    fn each_problem_is_named() {
        assert_eq!(quiet().judge(false), [Problem::Database]);
        let mut full = quiet();
        full.connections.0 = 80;
        for (free, total) in [(4 * GIB, 30 * GIB), (90 * GIB, 1000 * GIB)] {
            full.disk = Some(Disk { free, total });
            let found = full.judge(true);
            assert_eq!(found, [Problem::Disk, Problem::Connections]);
        }
        let mut busy = quiet();
        busy.lately.answers = 1000;
        (busy.lately.failed, busy.lately.limited) = (10, 200);
        assert_eq!(busy.judge(true), [Problem::Failing, Problem::Limiting]);
        (busy.lately.failed, busy.lately.limited) = (9, 199);
        assert_eq!(busy.judge(true), [], "under their share");
        busy.lately.answers = 4;
        (busy.lately.failed, busy.lately.limited) = (4, 4);
        assert_eq!(busy.judge(true), [], "too few to say anything");
    }

    #[test]
    fn only_loopback_addresses_are_taken() {
        assert!(parse_bind("127.0.0.1:8081").is_some());
        assert!(parse_bind("[::1]:8081").is_some());
        for bad in ["0.0.0.0:8081", "192.0.2.1:8081", "127.0.0.1", "8081", ""] {
            assert_eq!(parse_bind(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_disk_of_a_folder_that_is_not_there_yet_is_that_of_its_parent() {
        let dir = tempfile::tempdir().unwrap();
        let here = disk(dir.path()).unwrap();
        assert!(here.total > 0 && here.free <= here.total);
        let below = disk(&dir.path().join("files/none")).unwrap();
        assert_eq!(below.total, here.total);
    }
}
