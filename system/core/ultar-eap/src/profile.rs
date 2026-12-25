//! What a person or an administrator says about a network that asks for a sign-in, and why a
//! sign-in ended.

use zeroize::Zeroizing;

/// How this device shows who it is, inside a tunnel whose server was checked.
#[derive(Clone)]
pub enum Method {
    /// a certificate of its own (PEM: the chain, and the key as PKCS#8, PKCS#1 or SEC1)
    Tls {
        chain: String,
        key: Zeroizing<String>,
    },
    /// PEAP with MS-CHAPv2: Windows servers, most companies
    Peap {
        password: Zeroizing<String>,
    },
    /// EAP-TTLS with the password itself (PAP): servers that only keep other hashes
    TtlsPap {
        password: Zeroizing<String>,
    },
    TtlsMschapV2 {
        password: Zeroizing<String>,
    },
}

/// Which server is the right one. There is no way to say "any": without a certificate that can be
/// checked there is no sign-in, since whoever sets up an access point of the same name would get
/// the password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trust {
    /// the certificate (or authority) of the operator, PEM; `domain`: also the name must fit, if
    /// one is given
    Certificate { pem: String, domain: Option<String> },
    /// the public authorities: then the name decides, and has to be given
    Public { domain: String },
}

/// One network's sign-in.
#[derive(Clone)]
pub struct Profile {
    pub method: Method,
    /// `name`, `name@realm` or `DOMAIN\name`
    pub identity: String,
    /// What goes over the air before the tunnel stands (`None`: `anonymous`, with the realm of the
    /// identity). With [`Method::Tls`] the identity itself, if none is given.
    pub outer: Option<String>,
    pub trust: Trust,
}

impl Profile {
    /// The name said outside of the tunnel.
    pub fn outer_identity(&self) -> String {
        match (&self.outer, &self.method) {
            (Some(o), _) => o.clone(),
            (None, Method::Tls { .. }) => self.identity.clone(),
            (None, _) => match self.identity.split_once('@') {
                Some((_, realm)) => format!("anonymous@{realm}"),
                None => "anonymous".into(),
            },
        }
    }
}

/// Why it did not work. What a person can change is told apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// the profile cannot be used: a certificate or key that cannot be read, a missing name
    Profile,
    /// no server certificate that leads to the trusted ones
    Untrusted,
    /// the server's certificate is for another name
    WrongName,
    /// the server's certificate is not valid now (or this device's clock is wrong)
    Expired,
    /// the server says no: wrong password or name, a locked account
    Refused,
    /// the server could not show that it knows the password too
    Impostor,
    /// the server does not take part in the method
    NoCommonMethod,
    /// something that does not belong here
    Protocol,
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Reason::Profile => "the sign-in data cannot be used",
            Reason::Untrusted => "the server's certificate is not trusted",
            Reason::WrongName => "the server's certificate is for another name",
            Reason::Expired => "the server's certificate is not valid at this time",
            Reason::Refused => "the server refused the sign-in",
            Reason::Impostor => "the server does not know the password",
            Reason::NoCommonMethod => "the server asks for another method",
            Reason::Protocol => "the server broke the protocol",
        })
    }
}
