//! Fernbild: the screen in the developer's browser, steered with mouse and keyboard. No port of its
//! own: the page answers only inside the SSH tunnel (`ssh -L 8080:127.0.0.1:5900 …`, key login)
//! and only while remote control is on (`sharing.remote_control`, read on every request).

use crate::dienst::Dienst;
use crate::msg::{FERNBILD_FEHLT, FERN_AUS};
use crate::steuern;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

/// The tunnel's target port that leads to this page instead of a TCP service.
pub const PORT: u32 = 5900;
const SEITE: &str = include_str!("fernbild.html");
const HTML: &str = "text/html; charset=utf-8";
const TEXT: &str = "text/plain; charset=utf-8";
const PNG: &str = "image/png";

/// Answers HTTP/1.1 requests on one tunnelled connection until the browser closes it.
pub async fn bedienen<S: AsyncRead + AsyncWrite + Unpin>(s: S, dienst: Dienst) {
    let mut s = BufReader::new(s);
    loop {
        let Some(ziel) = anfrage(&mut s).await else {
            return;
        };
        let Some((status, art, rumpf)) = dienst.fernbild(&ziel).await else {
            return;
        };
        let kopf = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {art}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\r\n",
            rumpf.len()
        );
        let w = s.get_mut();
        if w.write_all(kopf.as_bytes()).await.is_err()
            || w.write_all(&rumpf).await.is_err()
            || w.flush().await.is_err()
        {
            return;
        }
    }
}

/// The target of the next request (its head lines are read and dropped); `None` at the end.
async fn anfrage<R: AsyncBufReadExt + Unpin>(s: &mut R) -> Option<String> {
    let mut zeile = String::new();
    if s.read_line(&mut zeile).await.ok()? == 0 {
        return None;
    }
    loop {
        let mut k = String::new();
        if s.read_line(&mut k).await.ok()? == 0 {
            return None;
        }
        if k.trim().is_empty() {
            break;
        }
    }
    Some(zeile.split_whitespace().nth(1).unwrap_or("/").to_string())
}

/// The answer to a request: status, content type, body. Made by the listening server, which reaches
/// screen and input ([`crate::dienst`]).
pub async fn antwort(ziel: &str) -> (&'static str, &'static str, Vec<u8>) {
    if !steuern::fern_erlaubt() {
        return ("403 Forbidden", TEXT, FERN_AUS.as_bytes().to_vec());
    }
    let (pfad, q) = ziel.split_once('?').unwrap_or((ziel, ""));
    if pfad == "/" {
        return ("200 OK", HTML, SEITE.as_bytes().to_vec());
    }
    if pfad == "/bild.png" {
        return match tokio::task::spawn_blocking(steuern::fb_png).await {
            Ok(Ok((b, _, _))) => ("200 OK", PNG, b),
            Ok(Err(e)) => ("500 Internal Server Error", TEXT, e.into_bytes()),
            Err(e) => (
                "500 Internal Server Error",
                TEXT,
                e.to_string().into_bytes(),
            ),
        };
    }
    let Some((w, roh)) = befehl(pfad, q) else {
        return ("404 Not Found", TEXT, FERNBILD_FEHLT.as_bytes().to_vec());
    };
    let r = tokio::task::spawn_blocking(move || {
        let w: Vec<&str> = w.iter().map(|x| x.as_str()).collect();
        steuern::befehl(&w, &roh)
    })
    .await;
    match r {
        Ok(Some(Ok(t))) => ("200 OK", TEXT, t.into_bytes()),
        Ok(Some(Err(e))) => ("400 Bad Request", TEXT, e.into_bytes()),
        Ok(None) => ("404 Not Found", TEXT, FERNBILD_FEHLT.as_bytes().to_vec()),
        Err(e) => (
            "500 Internal Server Error",
            TEXT,
            e.to_string().into_bytes(),
        ),
    }
}

/// A request of the page as a command of the developer access (words, whole line).
fn befehl(pfad: &str, q: &str) -> Option<(Vec<String>, String)> {
    let f = |n: &str| feld(q, n);
    let w: Vec<String> = match pfad {
        "/tippen" => vec!["tippen".into(), zahl(f("x")?)?, zahl(f("y")?)?],
        "/wischen" => vec![
            "wischen".into(),
            zahl(f("x1")?)?,
            zahl(f("y1")?)?,
            zahl(f("x2")?)?,
            zahl(f("y2")?)?,
            f("ms")
                .and_then(|m| m.parse::<u64>().ok())
                .unwrap_or(300)
                .to_string(),
        ],
        "/taste" => vec!["taste".into(), f("n")?],
        "/text" => {
            let t = f("t")?;
            return Some((vec!["text".into()], format!("text {t}")));
        }
        _ => return None,
    };
    let roh = w.join(" ");
    Some((w, roh))
}

/// A share of the screen (0–1), always written with a point so that it is read as a share.
fn zahl(t: String) -> Option<String> {
    let v: f32 = t.parse().ok()?;
    (0.0..=1.0).contains(&v).then(|| format!("{v:.4}"))
}

/// Value `name` of the query, percent-decoded (`+` is a space).
fn feld(q: &str, name: &str) -> Option<String> {
    let roh = q
        .split('&')
        .find_map(|p| p.strip_prefix(name)?.strip_prefix('='))?;
    let b = roh.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).ok()?;
                out.push(u8::from_str_radix(h, 16).ok()?);
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anfragen_werden_befehle() {
        let (w, _) = befehl("/tippen", "x=0.5&y=1").unwrap();
        assert_eq!(w, ["tippen", "0.5000", "1.0000"]);
        assert!(befehl("/tippen", "x=2&y=0.1").is_none());
        let (w, roh) = befehl("/text", "t=Hallo%20Welt%21").unwrap();
        assert_eq!((w.len(), roh.as_str()), (1, "text Hallo Welt!"));
        let (w, _) = befehl("/wischen", "x1=0&y1=0&x2=1&y2=1&ms=120").unwrap();
        assert_eq!(w.last().unwrap(), "120");
        assert!(befehl("/rm", "").is_none());
        assert_eq!(feld("t=%D8%B3", "t").as_deref(), Some("س"));
        assert!(feld("t=%ZZ", "t").is_none());
    }
}
