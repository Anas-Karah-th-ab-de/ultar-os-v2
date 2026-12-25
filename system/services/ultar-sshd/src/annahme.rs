//! Taking connections, with deadlines (SECURITY-AUDIT S-03, PRE-PRODUCTION-REMEDIATION-PLAN 5.1).
//!
//! * [`ANMELDEFRIST`]: a connection that has not signed in with a key after 30 s is cut – a
//!   key-based client signs in within a second; slow or silent connections only hold a place.
//! * [`LEERLAUF`]: a signed-in connection without data on any of its channels (shell, command,
//!   SFTP, forward, remote picture) for 15 min is cut – a forgotten terminal does not stay a way in.
//!   Keepalive answers do not count as activity: russh's own `inactivity_timeout` (kept as a
//!   backstop) restarts with every one of them, so the cut is done here, on the connection itself
//!   ([`Leitung`]): it does not need the session to read a message.
//! * [`KEEPALIVE`] × [`KEEPALIVE_MAX`]: a peer that is gone (no answer to three keepalives a minute
//!   apart) ends after at most about four minutes, with its processes.
//! * [`VERSUCHE`] keys per connection (OpenSSH's `MaxAuthTries` 6: an agent offers several), each
//!   rejection takes [`ABLEHNUNG`]; at most [`HOECHSTENS`] connections at once, more are closed
//!   right away.

use crate::dienst;
use russh::keys::PrivateKey;
use russh::server::Config;
use russh::{MethodKind, MethodSet, SshId};
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, Semaphore};
use tokio::time::Sleep;

/// Time to sign in.
pub const ANMELDEFRIST: Duration = Duration::from_secs(30);
/// Time without data after which a signed-in connection ends.
pub const LEERLAUF: Duration = Duration::from_secs(15 * 60);
/// Keepalive interval (only when nothing came from the peer).
pub const KEEPALIVE: Duration = Duration::from_secs(60);
/// Keepalives without answer before the connection ends.
pub const KEEPALIVE_MAX: usize = 3;
/// Keys a connection may try.
pub const VERSUCHE: usize = 6;
/// Time every rejected key costs.
pub const ABLEHNUNG: Duration = Duration::from_secs(2);
/// Connections at once.
pub const HOECHSTENS: usize = 16;

/// The server's settings with the deadlines above.
pub fn config(key: PrivateKey, server_id: SshId) -> Config {
    Config {
        keys: vec![key],
        methods: MethodSet::from(&[MethodKind::PublicKey][..]),
        auth_rejection_time: ABLEHNUNG,
        auth_rejection_time_initial: Some(Duration::ZERO),
        max_auth_attempts: VERSUCHE,
        inactivity_timeout: Some(LEERLAUF),
        keepalive_interval: Some(KEEPALIVE),
        keepalive_max: KEEPALIVE_MAX,
        server_id,
        ..Default::default()
    }
}

/// The clock of one connection: when it began, whether it signed in, its last data.
#[derive(Clone)]
pub struct Zeit(Arc<Uhr>);

struct Uhr {
    start: Instant,
    zuletzt_ms: AtomicU64,
    angemeldet: AtomicBool,
    geschnitten: AtomicBool,
    anmeldefrist: Duration,
    leerlauf: Duration,
}

impl Default for Zeit {
    fn default() -> Self {
        Zeit::mit(ANMELDEFRIST, LEERLAUF)
    }
}

impl Zeit {
    /// A clock with other deadlines (tests).
    pub fn mit(anmeldefrist: Duration, leerlauf: Duration) -> Zeit {
        Zeit(Arc::new(Uhr {
            start: Instant::now(),
            zuletzt_ms: AtomicU64::new(0),
            angemeldet: AtomicBool::new(false),
            geschnitten: AtomicBool::new(false),
            anmeldefrist,
            leerlauf,
        }))
    }

    /// Data moved on a channel.
    pub fn regt(&self) {
        let ms = u64::try_from(self.0.start.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.0.zuletzt_ms.store(ms, Ordering::Relaxed);
    }

    /// Signed in with a key.
    pub fn anmelden(&self) {
        self.regt();
        self.0.angemeldet.store(true, Ordering::Relaxed);
    }

    /// When the connection ends without further data.
    fn frist(&self) -> Instant {
        let zuletzt = Duration::from_millis(self.0.zuletzt_ms.load(Ordering::Relaxed));
        let angemeldet = self.0.angemeldet.load(Ordering::Relaxed);
        self.0.start + ab_start(angemeldet, zuletzt, self.0.anmeldefrist, self.0.leerlauf)
    }

    /// Why the connection was cut, if it was.
    pub fn abgelaufen(&self) -> Option<&'static str> {
        if !self.0.geschnitten.load(Ordering::Relaxed) {
            return None;
        }
        Some(if self.0.angemeldet.load(Ordering::Relaxed) {
            "Leerlauf abgelaufen"
        } else {
            "Anmeldefrist abgelaufen"
        })
    }
}

/// The deadline counted from the start: the sign-in deadline, after signing in the idle time
/// after the last data.
fn ab_start(
    angemeldet: bool,
    zuletzt: Duration,
    anmeldefrist: Duration,
    leerlauf: Duration,
) -> Duration {
    if angemeldet {
        zuletzt + leerlauf
    } else {
        anmeldefrist
    }
}

/// The connection to the peer: reading fails with `TimedOut` once the clock's deadline passed –
/// the session ends, and with it every channel and its processes.
pub struct Leitung<S> {
    innen: S,
    zeit: Zeit,
    wecker: Pin<Box<Sleep>>,
}

impl<S> Leitung<S> {
    pub fn neu(innen: S, zeit: Zeit) -> Self {
        let wecker = Box::pin(tokio::time::sleep_until(zeit.frist().into()));
        Leitung {
            innen,
            zeit,
            wecker,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Leitung<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let l = self.get_mut();
        let frist = l.zeit.frist();
        if Instant::now() >= frist {
            l.zeit.0.geschnitten.store(true, Ordering::Relaxed);
            let grund = l.zeit.abgelaufen().unwrap_or_default();
            return Poll::Ready(Err(io::Error::new(io::ErrorKind::TimedOut, grund)));
        }
        if let Poll::Ready(r) = Pin::new(&mut l.innen).poll_read(cx, buf) {
            return Poll::Ready(r);
        }
        if l.wecker.deadline() != frist.into() {
            l.wecker.as_mut().reset(frist.into());
        }
        // the alarm wakes this read: then the deadline is looked at again
        if l.wecker.as_mut().poll(cx).is_ready() {
            cx.waker().wake_by_ref();
        }
        Poll::Pending
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Leitung<S> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, b: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().innen).poll_write(cx, b)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().innen).poll_flush(cx)
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().innen).poll_shutdown(cx)
    }
}

/// A channel's stream whose data counts as activity (forwards, remote picture).
pub struct Bewegt<S> {
    innen: S,
    zeit: Zeit,
}

impl<S> Bewegt<S> {
    pub fn neu(innen: S, zeit: Zeit) -> Self {
        Bewegt { innen, zeit }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Bewegt<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let b = self.get_mut();
        let vorher = buf.filled().len();
        let r = Pin::new(&mut b.innen).poll_read(cx, buf);
        if buf.filled().len() > vorher {
            b.zeit.regt();
        }
        r
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Bewegt<S> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, d: &[u8]) -> Poll<io::Result<usize>> {
        let b = self.get_mut();
        let r = Pin::new(&mut b.innen).poll_write(cx, d);
        if matches!(r, Poll::Ready(Ok(n)) if n > 0) {
            b.zeit.regt();
        }
        r
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().innen).poll_flush(cx)
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().innen).poll_shutdown(cx)
    }
}
/// Takes connections on `port` for ever, each in a process of its own ([`crate::verbindung`]); more
/// than [`HOECHSTENS`] at once are closed right away. `wirt`: the host key each process signs with.
pub async fn annehmen(wirt: Arc<str>, port: u16) -> io::Result<()> {
    let l = TcpListener::bind(("0.0.0.0", port)).await?;
    let plaetze = Arc::new(Semaphore::new(HOECHSTENS));
    // starting a process and ending every leftover of the session user exclude each other: a new
    // connection's process is one of that user's
    let tor = Arc::new(Mutex::new(()));
    loop {
        let (tcp, adr) = match l.accept().await {
            Ok(x) => x,
            Err(e) => {
                crate::log(&format!("annehmen: {e}"));
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        let halt = tor.lock().await;
        let Ok(platz) = plaetze.clone().try_acquire_owned() else {
            crate::log(&format!(
                "{adr}: schon {HOECHSTENS} Verbindungen, abgewiesen"
            ));
            continue;
        };
        let kind = match dienst::starten(tcp, &adr.to_string()) {
            Ok(x) => x,
            Err(e) => {
                crate::log(&format!("{adr}: Prozess der Verbindung: {e}"));
                continue;
            }
        };
        drop(halt);
        let (wirt, tor) = (wirt.clone(), tor.clone());
        tokio::spawn(async move {
            dienst::bedienen(kind, &wirt, &adr.to_string()).await;
            // the last connection is gone (only this place is still taken): what its channels
            // could not find – a program that left its group and whose parent ended – ends now
            let _halt = tor.lock().await;
            if platz.semaphore().available_permits() + 1 == HOECHSTENS {
                let n = crate::sitzung::alle_beenden();
                if n > 0 {
                    crate::log(&format!("{n} Prozesse beendeter Sitzungen beendet"));
                }
            }
            drop(platz);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::ssh_key::private::Ed25519Keypair;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const KURZ: Duration = Duration::from_millis(150);

    #[test]
    fn fristen() {
        let (a, l) = (ANMELDEFRIST, LEERLAUF);
        assert_eq!(
            ab_start(false, Duration::from_secs(99), a, l),
            a,
            "data before sign-in does not count"
        );
        assert_eq!(
            ab_start(true, Duration::from_secs(60), a, l),
            Duration::from_secs(60) + l
        );
        assert!(ANMELDEFRIST < KEEPALIVE && KEEPALIVE * KEEPALIVE_MAX as u32 <= LEERLAUF);
        assert_eq!(LEERLAUF, Duration::from_secs(900));
        let key = PrivateKey::from(Ed25519Keypair::from_seed(&[1u8; 32]));
        let c = config(key, SshId::Standard("SSH-2.0-test".into()));
        assert_eq!(c.inactivity_timeout, Some(LEERLAUF));
        assert_eq!(
            (c.keepalive_interval, c.keepalive_max, c.max_auth_attempts),
            (Some(KEEPALIVE), 3, 6)
        );
    }

    #[tokio::test]
    async fn ohne_anmeldung_wird_geschnitten() {
        let (a, mut b) = tokio::io::duplex(64);
        // measured from before the deadline's start, so the check holds however long setup takes
        let t = Instant::now();
        let zeit = Zeit::mit(KURZ, Duration::from_secs(60));
        let mut l = Leitung::neu(a, zeit.clone());
        b.write_all(b"SSH-2.0-x\r\n").await.unwrap();
        let mut buf = [0u8; 64];
        assert!(
            l.read(&mut buf).await.unwrap() > 0,
            "data before the deadline is read"
        );
        let e = l.read(&mut buf).await.unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
        assert!(t.elapsed() >= KURZ);
        assert_eq!(zeit.abgelaufen(), Some("Anmeldefrist abgelaufen"));
    }

    #[tokio::test]
    async fn daten_halten_die_verbindung_offen() {
        let (a, _b) = tokio::io::duplex(64);
        let (c, mut d) = tokio::io::duplex(64);
        let t = Instant::now();
        let zeit = Zeit::mit(Duration::from_secs(60), KURZ);
        zeit.anmelden();
        let mut l = Leitung::neu(a, zeit.clone());
        let mut kanal = Bewegt::neu(c, zeit.clone());
        let lesen = tokio::spawn(async move {
            let mut buf = [0u8; 8];
            l.read(&mut buf).await.unwrap_err().kind()
        });
        for _ in 0..6 {
            tokio::time::sleep(KURZ / 3).await;
            d.write_all(b"x").await.unwrap();
            let mut buf = [0u8; 1];
            kanal.read_exact(&mut buf).await.unwrap();
        }
        assert!(zeit.abgelaufen().is_none(), "kept open by channel data");
        assert_eq!(
            lesen.await.unwrap(),
            io::ErrorKind::TimedOut,
            "cut once the data stops"
        );
        assert!(t.elapsed() >= KURZ * 2);
        assert_eq!(zeit.abgelaufen(), Some("Leerlauf abgelaufen"));
    }
}
