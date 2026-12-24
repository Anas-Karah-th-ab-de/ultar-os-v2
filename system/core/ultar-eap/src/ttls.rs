//! Inside an EAP-TTLS tunnel (RFC 5281 §11): the device says who it is as soon as the tunnel
//! stands, in attributes.

use crate::avp::{self, MICROSOFT};
use crate::mschap;
use crate::profile::Reason;
use crate::tunnel::Tunnel;
use crate::Random;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

pub(crate) struct Ttls {
    identity: String,
    password: Zeroizing<String>,
    /// MS-CHAPv2 instead of the password itself
    mschap: bool,
    said: bool,
    /// what the server has to answer (its number, and that it knows the password)
    proof: Option<Vec<u8>>,
    refused: bool,
}

impl Ttls {
    pub fn new(identity: &str, password: &Zeroizing<String>, mschap: bool) -> Ttls {
        Ttls {
            identity: identity.to_owned(),
            password: password.clone(),
            mschap,
            said: false,
            proof: None,
            refused: false,
        }
    }

    /// Everything this side can check has happened. With PAP the server's own "success" is all
    /// there is: the certificate alone says that it comes from the right one.
    pub fn done(&self) -> bool {
        self.said && self.proof.is_none() && !self.refused
    }

    pub fn refused(&self) -> bool {
        self.refused
    }

    /// The tunnel stands and `plain` came through it. Returns what goes into the tunnel now.
    pub fn receive(
        &mut self,
        plain: &[u8],
        tunnel: &Tunnel,
        random: &mut Random,
    ) -> Result<Option<Vec<u8>>, Reason> {
        if !self.said {
            self.said = true;
            return self.attributes(tunnel, random).map(Some);
        }
        let Some(proof) = &self.proof else {
            return Ok(None);
        };
        if avp::find(plain, MICROSOFT, avp::MS_CHAP_ERROR).is_some() {
            (self.refused, self.proof) = (true, None);
        } else if let Some(said) = avp::find(plain, MICROSOFT, avp::MS_CHAP2_SUCCESS) {
            if !bool::from(said.get(..proof.len()).unwrap_or_default().ct_eq(proof)) {
                return Err(Reason::Impostor);
            }
            self.proof = None;
        }
        Ok(None)
    }

    fn attributes(&mut self, tunnel: &Tunnel, random: &mut Random) -> Result<Vec<u8>, Reason> {
        let mut out = Vec::new();
        avp::put(&mut out, 0, avp::USER_NAME, self.identity.as_bytes());
        if !self.mschap {
            // filled up, so that the length of the password is not to be seen from outside
            let mut p = Zeroizing::new(self.password.as_bytes().to_vec());
            let filled = p.len().next_multiple_of(16).max(16);
            p.resize(filled, 0);
            avp::put(&mut out, 0, avp::USER_PASSWORD, &p);
            return Ok(out);
        }
        let given = tunnel.challenge()?;
        let server: [u8; 16] = given[..16].try_into().map_err(|_| Reason::Protocol)?;
        let mut own = [0; 16];
        if !random(&mut own) {
            return Err(Reason::Protocol);
        }
        let hash = mschap::password_hash(&self.password);
        let response = mschap::response(&hash, &own, &server, &self.identity);
        let proof = mschap::server_proof(&hash, &response, &own, &server, &self.identity);
        self.proof = Some([&given[16..], proof.as_bytes()].concat());
        avp::put(&mut out, MICROSOFT, avp::MS_CHAP_CHALLENGE, &server);
        let r = [&given[16..], &[0], &own, &[0; 8], &response].concat();
        avp::put(&mut out, MICROSOFT, avp::MS_CHAP2_RESPONSE, &r);
        Ok(out)
    }
}
