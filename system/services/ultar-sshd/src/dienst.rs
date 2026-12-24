//! What the process of a connection ([`crate::verbindung`]) asks of the listening server, and the
//! server's answers.
//!
//! The server keeps the rights ([`crate::sitzung::DIENST_RECHTE`]), the folder with the key list,
//! screen and input; the connection's process has none of them. Over a socket pair it can ask four
//! things: whether a public key is allowed, for the output of a built-in command (`kernlog`, `info`,
//! the remote control), for a page of the remote picture, and to end what a program of a channel has
//! left behind (processes of the session user only). The last three are answered only once an
//! allowed key has signed in, and the remote control only while its switch is on, as before. The
//! server does not see the signature itself: a connection's process that was taken over **before**
//! the sign-in can claim one if it knows an allowed public key, and then reaches the built-in
//! commands – never the key list, another user or a file of the system.
//!
//! Frames: length (u32, big endian), then that many bytes; a request begins with its kind. The first
//! frame is the server's: the host key.

use crate::{annahme, eingebaut, fernbild, schluessel_erlaubt, sitzung};
use russh::keys::ssh_key::HashAlg;
use russh::keys::PublicKey;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream as StdUnixStream;
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UnixStream};
use tokio::sync::Mutex;

const ANGEBOT: u8 = b'?';
const ANMELDUNG: u8 = b'!';
const BEFEHL: u8 = b'b';
const FERNBILD: u8 = b'f';
const BAUM: u8 = b'e';
/// Longest request (a command line, a key) and answer (a screenshot).
const ANFRAGE_MAX: u32 = 64 << 10;
const ANTWORT_MAX: u32 = 64 << 20;

async fn senden(s: &mut UnixStream, teile: &[&[u8]]) -> io::Result<()> {
    let n: usize = teile.iter().map(|t| t.len()).sum();
    let n = u32::try_from(n).map_err(io::Error::other)?;
    s.write_all(&n.to_be_bytes()).await?;
    for t in teile {
        s.write_all(t).await?;
    }
    Ok(())
}

async fn empfangen(s: &mut UnixStream, max: u32) -> io::Result<Vec<u8>> {
    let n = s.read_u32().await?;
    if n > max {
        return Err(io::Error::other("Nachricht zu lang"));
    }
    let mut b = vec![0; n as usize];
    s.read_exact(&mut b).await?;
    Ok(b)
}

/// The connection's side.
#[derive(Clone)]
pub struct Dienst(Arc<Mutex<UnixStream>>);

impl Dienst {
    /// The control socket and the host key that comes first on it.
    pub async fn verbinden(fd: OwnedFd) -> io::Result<(Self, String)> {
        let s = StdUnixStream::from(fd);
        s.set_nonblocking(true)?;
        let mut s = UnixStream::from_std(s)?;
        let k = empfangen(&mut s, ANFRAGE_MAX).await?;
        let k = String::from_utf8(k).map_err(io::Error::other)?;
        Ok((Dienst(Arc::new(Mutex::new(s))), k))
    }

    async fn fragen(&self, art: u8, teile: &[&[u8]]) -> Option<Vec<u8>> {
        let mut alle: Vec<&[u8]> = vec![std::slice::from_ref(&art)];
        alle.extend(teile);
        let mut s = self.0.lock().await;
        senden(&mut s, &alle).await.ok()?;
        empfangen(&mut s, ANTWORT_MAX).await.ok()
    }

    /// May this key sign in? `nutzer`: it did (its signature is checked), with this name.
    pub async fn schluessel(&self, k: &PublicKey, nutzer: Option<&str>) -> bool {
        let Ok(k) = k.to_openssh() else { return false };
        let a = match nutzer {
            None => self.fragen(ANGEBOT, &[k.as_bytes()]).await,
            Some(n) => {
                let n = n.replace('\n', " ");
                self.fragen(ANMELDUNG, &[k.as_bytes(), b"\n", n.as_bytes()])
                    .await
            }
        };
        a.as_deref() == Some(b"ja")
    }

    /// Output and exit code of a built-in command; `None`: not one.
    pub async fn befehl(&self, zeile: &str) -> Option<(String, u32)> {
        if !crate::einfach(zeile) {
            return None;
        }
        let a = self.fragen(BEFEHL, &[zeile.as_bytes()]).await?;
        let (code, text) = a.split_first_chunk::<4>()?;
        Some((
            String::from_utf8_lossy(text).into_owned(),
            u32::from_be_bytes(*code),
        ))
    }

    /// Ends the program `pid` of a channel with all it started ([`sitzung::baum_beenden`]). A process
    /// without a right signals only its descendants, and a background job whose parent has ended is
    /// not one any more: the server does it.
    pub async fn baum_beenden(&self, pid: i32) {
        self.fragen(BAUM, &[pid.to_string().as_bytes()]).await;
    }

    /// Status, content type and body of a page of the remote picture.
    pub async fn fernbild(&self, ziel: &str) -> Option<(String, String, Vec<u8>)> {
        let a = self.fragen(FERNBILD, &[ziel.as_bytes()]).await?;
        let mut t = a.splitn(3, |b| *b == b'\n');
        let mut zeile = || Some(String::from_utf8_lossy(t.next()?).into_owned());
        let (status, art) = (zeile()?, zeile()?);
        Some((status, art, t.next()?.to_vec()))
    }
}

/// The process of a connection and the server's end of its control socket.
pub struct Kind {
    prozess: Child,
    steuer: UnixStream,
}

/// Starts the process of the connection `tcp`: as the session user, without rights. It ends with the
/// server.
pub fn starten(tcp: TcpStream, adr: &str) -> io::Result<Kind> {
    let (hier, dort) = StdUnixStream::pair()?;
    hier.set_nonblocking(true)?;
    let mut c = sitzung::befehl(&std::env::current_exe()?.to_string_lossy(), &crate::heim());
    c.arg("verbindung").arg(adr);
    if let Some(d) = crate::WERKZEUG_DIR.get().cloned().flatten() {
        c.env(crate::WERKZEUG_ENV, d);
    }
    c.stdin(Stdio::from(OwnedFd::from(dort)))
        .stdout(Stdio::from(OwnedFd::from(tcp.into_std()?)));
    Ok(Kind {
        prozess: c.spawn()?,
        steuer: UnixStream::from_std(hier)?,
    })
}

/// Answers the process of a connection until it ends.
pub async fn bedienen(mut kind: Kind, wirt: &str, adr: &str) {
    let mut angemeldet = false;
    if senden(&mut kind.steuer, &[wirt.as_bytes()]).await.is_ok() {
        // the process cuts a connection that does not sign in; one that does not is ended here
        let frist = tokio::time::sleep(annahme::ANMELDEFRIST + Duration::from_secs(10));
        tokio::pin!(frist);
        loop {
            let a = tokio::select! {
                a = empfangen(&mut kind.steuer, ANFRAGE_MAX) => a,
                () = &mut frist, if !angemeldet => break,
            };
            let Ok(a) = a else { break };
            let antwort = antworten(&a, adr, &mut angemeldet).await;
            if senden(&mut kind.steuer, &[&antwort]).await.is_err() {
                break;
            }
        }
    }
    // closed: the process has ended or is about to; what it still does then has a time limit
    let mut p = kind.prozess;
    for _ in 0..150 {
        if !matches!(p.try_wait(), Ok(None)) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let _ = p.kill();
    let _ = tokio::task::spawn_blocking(move || p.wait()).await;
}

/// The answer to one request (`angemeldet`: an allowed key has signed in on this connection).
async fn antworten(a: &[u8], adr: &str, angemeldet: &mut bool) -> Vec<u8> {
    let Some((art, rest)) = a.split_first() else {
        return Vec::new();
    };
    let Ok(text) = std::str::from_utf8(rest) else {
        return Vec::new();
    };
    match *art {
        ANGEBOT => ja(PublicKey::from_openssh(text).is_ok_and(|k| schluessel_erlaubt(&k))),
        ANMELDUNG => {
            let (k, nutzer) = text.split_once('\n').unwrap_or((text, "?"));
            let Ok(k) = PublicKey::from_openssh(k) else {
                return ja(false);
            };
            let gilt = schluessel_erlaubt(&k);
            *angemeldet |= gilt;
            crate::log(&format!(
                "{}: {nutzer} von {adr} ({})",
                if gilt { "angemeldet" } else { "abgelehnt" },
                k.fingerprint(HashAlg::Sha256)
            ));
            ja(gilt)
        }
        BEFEHL if *angemeldet => {
            let zeile = text.to_string();
            let r = tokio::task::spawn_blocking(move || eingebaut(&zeile)).await;
            match r {
                Ok(Some((t, code))) => [&code.to_be_bytes()[..], t.as_bytes()].concat(),
                _ => Vec::new(),
            }
        }
        BAUM if *angemeldet => {
            if let Some(pid) = text.parse().ok().filter(|p| *p > 1) {
                let _ = tokio::task::spawn_blocking(move || sitzung::baum_beenden(pid)).await;
            }
            Vec::new()
        }
        FERNBILD if *angemeldet => {
            let (status, art, rumpf) = fernbild::antwort(text).await;
            [status.as_bytes(), b"\n", art.as_bytes(), b"\n", &rumpf].concat()
        }
        _ => Vec::new(),
    }
}

fn ja(ja: bool) -> Vec<u8> {
    if ja {
        b"ja".to_vec()
    } else {
        b"nein".to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn nothing_but_key_questions_before_the_sign_in() {
        let mut angemeldet = false;
        for a in [&b"binfo"[..], b"bkernlog", b"f/bild.png", b"f/", b"x", b""] {
            assert_eq!(antworten(a, "test", &mut angemeldet).await, b"", "{a:?}");
        }
        // a key that is not on the list does not sign in
        let fremd = PublicKey::from(russh::keys::ssh_key::public::Ed25519PublicKey([7; 32]));
        let f = fremd.to_openssh().unwrap();
        for art in ["?", "!"] {
            let a = format!("{art}{f}\nroot");
            assert_eq!(antworten(a.as_bytes(), "t", &mut angemeldet).await, b"nein");
        }
        assert!(!angemeldet);
        angemeldet = true;
        let a = antworten(b"binfo", "test", &mut angemeldet).await;
        assert!(a.len() > 4 && a[..4] == [0; 4]);
        // not a built-in command: empty, the connection runs it itself
        assert_eq!(antworten(b"bls -la", "test", &mut angemeldet).await, b"");
    }

    #[tokio::test]
    async fn questions_and_answers_over_the_socket() {
        let (a, b) = StdUnixStream::pair().unwrap();
        a.set_nonblocking(true).unwrap();
        let mut hier = UnixStream::from_std(a).unwrap();
        let server = tokio::spawn(async move {
            senden(&mut hier, &[b"wirt"]).await.unwrap();
            let mut angemeldet = true;
            while let Ok(q) = empfangen(&mut hier, ANFRAGE_MAX).await {
                let r = antworten(&q, "test", &mut angemeldet).await;
                senden(&mut hier, &[&r]).await.unwrap();
            }
        });
        let (d, k) = Dienst::verbinden(b.into()).await.unwrap();
        assert_eq!(k, "wirt");
        let (t, code) = d.befehl("ultar-hilfe").await.unwrap();
        assert!(code == 0 && t.contains("kernlog"));
        assert!(d.befehl("ls -la").await.is_none());
        assert!(d.befehl("a; b").await.is_none());
        let (status, art, _) = d.fernbild("/").await.unwrap();
        assert!(status.starts_with("403") || status.starts_with("200"));
        assert!(art.contains("charset=utf-8"), "{art}");
        drop(d);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn a_request_longer_than_allowed_ends_the_connection() {
        let (mut a, mut b) = UnixStream::pair().unwrap();
        a.write_all(&(ANFRAGE_MAX + 1).to_be_bytes()).await.unwrap();
        assert!(empfangen(&mut b, ANFRAGE_MAX).await.is_err());
    }
}
