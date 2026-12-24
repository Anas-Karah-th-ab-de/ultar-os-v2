//! The accept loop: every limit of the process towards slow or numerous clients is set here.
//!
//! * A connection must send the head of its request within [`HEADER_READ_TIMEOUT`], or it is
//!   closed. (The whole request, body included, has [`crate::guard::REQUEST_TIMEOUT`].)
//! * At most `max_connections` connections are open, at most `max_connections_per_peer` per
//!   client; when full, the oldest idle connection gives way ([`crate::conntable`]).
//! * A client that takes nothing of its answer for [`STALL`] is hung up on: a download that
//!   nobody reads would otherwise hold its connection, file and place for good.
//!
//! The reverse proxy in front has limits of its own; these hold without it.

use crate::conntable::{BusyGuard, Slot};
use crate::AppState;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::Extension;
use hyper::body::Incoming;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tower::ServiceExt;

/// Time a client has to send a complete request head.
pub const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Connections open at the same time when not configured.
pub const DEFAULT_MAX_CONNECTIONS: usize = 4096;
/// Connections of one client (IPv4 address or IPv6 /64) when not configured.
pub const DEFAULT_MAX_CONNECTIONS_PER_PEER: usize = 64;
/// A client that takes nothing of its answer for this long is hung up on.
pub const STALL: Duration = Duration::from_secs(120);
/// How often that is looked at.
const STALL_CHECK: Duration = Duration::from_secs(10);
/// Pause after a failed `accept` (for example: no file descriptors left).
const ACCEPT_BACKOFF: Duration = Duration::from_millis(50);

/// Parses the connection cap (16 to 1 000 000).
pub fn parse_max_connections(text: &str) -> Option<usize> {
    text.trim()
        .parse::<usize>()
        .ok()
        .filter(|n| (16..=1_000_000).contains(n))
}

/// Parses the per-client connection cap (1 to 1 000 000).
pub fn parse_max_connections_per_peer(text: &str) -> Option<usize> {
    text.trim()
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=1_000_000).contains(n))
}

/// When the connection last asked for more of the answer it sends. It asks as soon as the client
/// has taken what was there, so silence means a client that does not read.
#[derive(Clone)]
struct Flow {
    since: Instant,
    /// Milliseconds after `since`; 0: no answer is being sent.
    asked: Arc<AtomicU64>,
}

impl Flow {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            asked: Arc::default(),
        }
    }

    fn now(&self) -> u64 {
        u64::try_from(self.since.elapsed().as_millis()).map_or(u64::MAX, |ms| ms.max(1))
    }

    fn moves(&self) {
        self.asked.store(self.now(), Ordering::SeqCst);
    }

    /// Resolves when an answer has stood still for `limit`.
    async fn stalled(&self, limit: Duration, check: Duration) {
        let limit = u64::try_from(limit.as_millis()).unwrap_or(u64::MAX);
        loop {
            tokio::time::sleep(check).await;
            let asked = self.asked.load(Ordering::SeqCst);
            if asked != 0 && self.now().saturating_sub(asked) >= limit {
                return;
            }
        }
    }
}

/// A response body that keeps its connection marked busy until it is sent or dropped.
struct TrackedBody {
    inner: Body,
    flow: Flow,
    _busy: BusyGuard,
}

impl Drop for TrackedBody {
    fn drop(&mut self) {
        self.flow.asked.store(0, Ordering::SeqCst);
    }
}

impl http_body::Body for TrackedBody {
    type Data = axum::body::Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        self.flow.moves();
        Pin::new(&mut self.inner).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> http_body::SizeHint {
        self.inner.size_hint()
    }
}

async fn connection(stream: TcpStream, peer: SocketAddr, app: axum::Router, slot: Slot) {
    let app = app.layer(Extension(ConnectInfo(peer)));
    let (busy, flow) = (slot.busy.clone(), Flow::new());
    let sending = flow.clone();
    let service = tower::service_fn(move |request: hyper::Request<Incoming>| {
        let (app, guard) = (app.clone(), BusyGuard::new(busy.clone()));
        let flow = sending.clone();
        async move {
            let response = app.oneshot(request).await?;
            flow.moves();
            let tracked = response.map(|inner| {
                Body::new(TrackedBody {
                    inner,
                    flow,
                    _busy: guard,
                })
            });
            Ok::<_, Infallible>(tracked)
        }
    });
    let mut http = hyper::server::conn::http1::Builder::new();
    http.timer(TokioTimer::new())
        .header_read_timeout(HEADER_READ_TIMEOUT);
    let served = http
        .serve_connection(TokioIo::new(stream), TowerToHyperService::new(service))
        .with_upgrades();
    // Errors are the client's (reset, timeout, malformed request); there is nothing to do.
    // Giving way drops the connection, which closes it.
    tokio::select! {
        _ = served => {}
        () = slot.evict.notified() => {}
        () = flow.stalled(STALL, STALL_CHECK) => tracing::info!(event = "answer_not_taken"),
    }
}

/// Serves the router on an already bound listener until `shutdown` resolves.
pub async fn serve<F>(
    listener: tokio::net::TcpListener,
    state: Arc<AppState>,
    shutdown: F,
) -> std::io::Result<()>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    let table = state.load.conns.clone();
    let app = crate::router(state);
    tokio::pin!(shutdown);
    loop {
        let accepted = tokio::select! {
            accepted = listener.accept() => accepted,
            () = &mut shutdown => return Ok(()),
        };
        match accepted {
            Ok((stream, peer)) => match table.admit(peer.ip()) {
                Some(slot) => {
                    tokio::spawn(connection(stream, peer, app.clone(), slot));
                }
                // Every connection within the bound is busy: this one is closed at once.
                None => drop(stream),
            },
            Err(e) => {
                tracing::warn!(event = "accept_failed", error = %e);
                tokio::time::sleep(ACCEPT_BACKOFF).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_an_answer_that_stands_still_ends_the_wait() {
        let (limit, check) = (Duration::from_millis(80), Duration::from_millis(5));
        let flow = Flow::new();
        let waits = |f: Flow| async move {
            let end = Duration::from_millis(400);
            tokio::time::timeout(end, f.stalled(limit, check))
                .await
                .is_ok()
        };
        assert!(!waits(flow.clone()).await, "no answer is being sent");
        flow.moves();
        assert!(waits(flow.clone()).await, "the client reads nothing");
        flow.asked.store(0, Ordering::SeqCst);
        assert!(!waits(flow).await, "the answer has ended");
    }

    #[test]
    fn connection_caps_from_text() {
        assert_eq!(parse_max_connections("4096"), Some(4096));
        assert_eq!(parse_max_connections(" 16 "), Some(16));
        for bad in ["15", "0", "-1", "x", "1000001"] {
            assert_eq!(parse_max_connections(bad), None, "{bad}");
        }
        assert_eq!(parse_max_connections_per_peer("1"), Some(1));
        for bad in ["0", "x", "1000001"] {
            assert_eq!(parse_max_connections_per_peer(bad), None, "{bad}");
        }
    }
}
