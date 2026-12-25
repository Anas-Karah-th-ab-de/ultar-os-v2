//! What the service and the cell say to each other, over one socket pair: the cell asks for
//! everything it wants from the network – connect, send, read, follow a redirect – and the
//! service answers. The cell never holds a connection itself. Each frame is its length (four
//! bytes, little endian, at most [`MAX_FRAME`]) and a postcard message; a longer or an unreadable
//! frame ends the conversation. The service trusts nothing it reads here: the cell works on
//! answers from outside.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::{Read, Write};

/// Longest frame.
pub const MAX_FRAME: usize = 80 * 1024;
/// Most bytes of one [`Ask::Send`] and one [`Reply::Bytes`].
pub const MAX_CHUNK: usize = 16 * 1024;

/// One application, as the cell gets it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// Its host.
    pub host: String,
    /// The port of its address.
    pub port: u16,
    /// Its address begins with `https`.
    pub secure: bool,
    /// Every confirmed port, the one of its address first.
    pub ports: Vec<u16>,
    /// How far it can be reached.
    pub reach: Reach,
    /// The code an application on the internet has to show.
    pub code: String,
}

/// From where an address is reached.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    /// Only from its own computer.
    Own,
    /// From a private network.
    Private,
    /// From the internet.
    Internet,
}

/// What the cell asks for or reports.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Connect to this place (a connection still open is closed).
    Open {
        /// Its host.
        host: String,
        /// Its port.
        port: u16,
    },
    /// Send these bytes.
    Send(Vec<u8>),
    /// What came, waiting at most this many milliseconds.
    Read(u32),
    /// The connection is no longer needed.
    Close,
    /// An answer from this place leads elsewhere: may the cell go there?
    Follow {
        /// The place of the answer.
        host: String,
        /// Its port.
        port: u16,
        /// It answered over TLS.
        secure: bool,
        /// Where it leads, as the answer says.
        location: String,
    },
    /// The application with this number shows the person's code.
    Proven(u16),
    /// Something was found.
    Found(Found),
    /// Everything was looked at.
    Done,
}

/// What the service answers. [`Ask::Close`], [`Ask::Proven`] and [`Ask::Found`] have no answer.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The first frame: what is tested.
    Job(Vec<App>),
    /// Connected; or: the bytes were sent.
    Ok,
    /// Nothing listens there.
    Closed,
    /// No answer in time.
    Silent,
    /// Not confirmed.
    Refused,
    /// What came.
    Bytes(Vec<u8>),
    /// The other side ended the connection.
    End,
    /// The redirect leads to this confirmed place.
    Place {
        /// Its host.
        host: String,
        /// Its port.
        port: u16,
        /// Over TLS.
        secure: bool,
    },
    /// The test is over: nothing more is answered.
    Over,
}

/// Something the cell found. Words from outside (`String`) are cut and cleaned by the service.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The number of its application.
    pub app: u16,
    /// The port.
    pub port: u16,
    /// Over TLS (for the address shown).
    pub secure: bool,
    /// The path, for something on a page.
    pub path: String,
    /// What.
    pub what: What,
}

/// The kinds of findings.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// The port answers; the service behind it, as far as it says so.
    Port(Service),
    /// The port of the address does not answer.
    Silent,
    /// A header names the software with its version.
    Version(String),
    /// Reached from other computers without encryption.
    Plain,
    /// A field for a password on such a page.
    PasswordPlain,
    /// The port of an `https` address does not speak TLS.
    NoTls,
    /// A certificate problem.
    Cert(Cert),
    /// Headers that protect visitors and are missing.
    Headers(Vec<Header>),
    /// A cookie of this name without these attributes.
    Cookie(String, Vec<Attribute>),
    /// `TRACE` sends the request back.
    Trace,
    /// A file that is not meant for visitors can be read ([`Found::path`]).
    Exposed,
    /// A folder's files are listed.
    Listing,
    /// An error page shows a stack trace.
    Details,
    /// Another site may read answers for signed-in people.
    Cors,
    /// It is on the internet and does not show the code.
    Unproven,
    /// A redirect to a place that is not confirmed: this one.
    LeadsOut(String),
}

/// What is behind an open port: as it greets, or as its number is known for.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    /// A web server.
    Web,
    /// Remote terminal, encrypted.
    Ssh,
    /// Files, unencrypted.
    Ftp,
    /// Remote terminal, unencrypted.
    Telnet,
    /// Mail (SMTP, IMAP, POP3).
    Mail,
    /// Windows file sharing.
    Smb,
    /// Directory of accounts.
    Ldap,
    /// Remote desktop (RDP, VNC).
    Desktop,
    /// Databases.
    MsSql,
    /// See [`Service::MsSql`].
    MySql,
    /// See [`Service::MsSql`].
    Postgres,
    /// See [`Service::MsSql`].
    Redis,
    /// See [`Service::MsSql`].
    Mongo,
    /// See [`Service::MsSql`].
    Elastic,
    /// See [`Service::MsSql`].
    Memcached,
    /// The control of a container host.
    Docker,
    /// It says nothing.
    Unknown,
}

impl Service {
    /// Its name; `None` for the two that have a word in the catalogue.
    pub const fn name(self) -> Option<&'static str> {
        Some(match self {
            Service::Web | Service::Unknown => return None,
            Service::Ssh => "SSH",
            Service::Ftp => "FTP",
            Service::Telnet => "Telnet",
            Service::Mail => "SMTP/IMAP",
            Service::Smb => "SMB",
            Service::Ldap => "LDAP",
            Service::Desktop => "RDP/VNC",
            Service::MsSql => "SQL Server",
            Service::MySql => "MySQL/MariaDB",
            Service::Postgres => "PostgreSQL",
            Service::Redis => "Redis",
            Service::Mongo => "MongoDB",
            Service::Elastic => "Elasticsearch",
            Service::Memcached => "Memcached",
            Service::Docker => "Docker",
        })
    }

    /// It is made for programs on the same computer or behind a firewall: open to a network it
    /// gives away data or control.
    pub const fn inner(self) -> bool {
        !matches!(
            self,
            Service::Web | Service::Ssh | Service::Mail | Service::Unknown
        )
    }

    /// The one a port number is known for.
    pub const fn of_port(port: u16) -> Service {
        match port {
            21 => Service::Ftp,
            22 => Service::Ssh,
            23 => Service::Telnet,
            25 | 110 | 143 | 465 | 587 | 993 | 995 => Service::Mail,
            139 | 445 => Service::Smb,
            389 | 636 => Service::Ldap,
            1433 => Service::MsSql,
            2375 | 2376 => Service::Docker,
            3306 => Service::MySql,
            3389 | 5900..=5909 => Service::Desktop,
            5432 => Service::Postgres,
            6379 => Service::Redis,
            9200 | 9300 => Service::Elastic,
            11211 => Service::Memcached,
            27017 => Service::Mongo,
            _ => Service::Unknown,
        }
    }
}

/// What is wrong with a certificate.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cert {
    /// Not valid today.
    Time,
    /// Valid, but not in two weeks.
    Soon,
    /// For another name.
    Name,
    /// From no known authority.
    Issuer,
}

/// The headers looked for.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Header {
    /// `Strict-Transport-Security` (over TLS only).
    Hsts,
    /// `Content-Security-Policy`.
    Csp,
    /// `X-Content-Type-Options: nosniff`.
    NoSniff,
    /// `X-Frame-Options`, or `frame-ancestors` in the policy.
    Frames,
    /// `Referrer-Policy`.
    Referrer,
}

impl Header {
    /// Its name.
    pub const fn name(self) -> &'static str {
        match self {
            Header::Hsts => "Strict-Transport-Security",
            Header::Csp => "Content-Security-Policy",
            Header::NoSniff => "X-Content-Type-Options",
            Header::Frames => "X-Frame-Options",
            Header::Referrer => "Referrer-Policy",
        }
    }
}

/// The attributes of a cookie looked for.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attribute {
    /// Only over TLS.
    Secure,
    /// Not for scripts.
    HttpOnly,
    /// Not with requests of other sites.
    SameSite,
}

impl Attribute {
    /// Its name.
    pub const fn name(self) -> &'static str {
        match self {
            Attribute::Secure => "Secure",
            Attribute::HttpOnly => "HttpOnly",
            Attribute::SameSite => "SameSite",
        }
    }
}

/// Writes one frame.
pub fn write<T: Serialize>(to: &mut impl Write, message: &T) -> std::io::Result<()> {
    let body = postcard::to_allocvec(message).map_err(std::io::Error::other)?;
    let len = u32::try_from(body.len())
        .ok()
        .filter(|l| *l as usize <= MAX_FRAME);
    let len = len.ok_or_else(|| std::io::Error::other("frame too long"))?;
    to.write_all(&len.to_le_bytes())?;
    to.write_all(&body)?;
    to.flush()
}

/// Reads one frame.
pub fn read<T: DeserializeOwned>(from: &mut impl Read) -> std::io::Result<T> {
    let mut len = [0u8; 4];
    from.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0u8; len];
    from.read_exact(&mut body)?;
    postcard::from_bytes(&body).map_err(|_| std::io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_comes_back_and_a_long_or_broken_one_ends_the_talk() {
        let mut pipe = Vec::new();
        let ask = Ask::Open {
            host: "shop.test".into(),
            port: 8443,
        };
        write(&mut pipe, &ask).unwrap();
        write(&mut pipe, &Ask::Done).unwrap();
        let mut from = pipe.as_slice();
        assert_eq!(read::<Ask>(&mut from).unwrap(), ask);
        assert_eq!(read::<Ask>(&mut from).unwrap(), Ask::Done);
        assert!(read::<Ask>(&mut from).is_err(), "the end");
        let long = u32::try_from(MAX_FRAME + 1).unwrap().to_le_bytes();
        assert!(read::<Ask>(&mut long.as_slice()).is_err());
        assert!(read::<Ask>(&mut [1, 0, 0, 0, 0xff].as_slice()).is_err());
        assert!(write(&mut Vec::new(), &Ask::Send(vec![0; MAX_FRAME])).is_err());
    }

    #[test]
    fn what_belongs_behind_a_firewall_is_known() {
        for port in [21, 23, 445, 2375, 3306, 5432, 6379, 9200, 27017] {
            let service = Service::of_port(port);
            assert!(service.inner() && service.name().is_some(), "{port}");
        }
        for port in [22, 25, 443, 8080] {
            assert!(!Service::of_port(port).inner(), "{port}");
        }
    }
}
