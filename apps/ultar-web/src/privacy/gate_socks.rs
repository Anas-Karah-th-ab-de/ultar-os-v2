//! The gate's way through a SOCKS5 proxy (Tor's port): the address with user and password, and
//! the handshake (SOCKS5 with the name, RFC 1928; user and password, RFC 1929).

use std::io::{self, Read, Write};
use std::net::{SocketAddrV4, TcpStream};
use std::time::Duration;

/// A SOCKS5 proxy the gate connects through (Tor's port, `socks5h://user:password@127.0.0.1:port`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Socks {
    /// Where the proxy listens (only 127.0.0.1 is taken).
    pub addr: SocketAddrV4,
    /// User name for RFC 1929.
    pub user: String,
    /// Password for RFC 1929.
    pub password: String,
}

impl Socks {
    /// Reads `socks5h://user:password@127.0.0.1:port`; anything else is `None`.
    pub fn parse(url: &str) -> Option<Socks> {
        let rest = url.strip_prefix("socks5h://")?;
        let (cred, at) = rest.rsplit_once('@')?;
        let (user, password) = cred.split_once(':')?;
        let addr: SocketAddrV4 = at.parse().ok()?;
        if !addr.ip().is_loopback() || user.len() > 255 || password.len() > 255 {
            return None;
        }
        Some(Socks {
            addr,
            user: user.to_string(),
            password: password.to_string(),
        })
    }
}

/// The SOCKS5 handshake: user and password, then `CONNECT` to the name.
pub(super) fn connect(s: &mut TcpStream, socks: &Socks, host: &str, port: u16) -> io::Result<()> {
    // Tor answers within its own circuit time; a site may take a while
    s.set_read_timeout(Some(Duration::from_secs(120)))?;
    s.write_all(&[5, 1, 2])?;
    let mut two = [0u8; 2];
    s.read_exact(&mut two)?;
    if two != [5, 2] {
        return Err(io::Error::other("socks: no user/password method"));
    }
    let mut auth = vec![1, socks.user.len() as u8];
    auth.extend_from_slice(socks.user.as_bytes());
    auth.push(socks.password.len() as u8);
    auth.extend_from_slice(socks.password.as_bytes());
    s.write_all(&auth)?;
    s.read_exact(&mut two)?;
    if two[1] != 0 {
        return Err(io::Error::other("socks: refused the password"));
    }
    let mut req = vec![5, 1, 0, 3, host.len() as u8];
    req.extend_from_slice(host.as_bytes());
    req.extend_from_slice(&port.to_be_bytes());
    s.write_all(&req)?;
    let mut head = [0u8; 4];
    s.read_exact(&mut head)?;
    if head[0] != 5 || head[1] != 0 {
        return Err(io::Error::other("socks: connect refused"));
    }
    let skip = match head[3] {
        1 => 4,
        4 => 16,
        3 => {
            let mut n = [0u8; 1];
            s.read_exact(&mut n)?;
            n[0] as usize
        }
        _ => return Err(io::Error::other("socks: bad reply")),
    };
    let mut rest = vec![0u8; skip + 2];
    s.read_exact(&mut rest)?;
    s.set_read_timeout(None)?;
    Ok(())
}
