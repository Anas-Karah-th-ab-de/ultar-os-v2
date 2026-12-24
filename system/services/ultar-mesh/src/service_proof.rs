//! The device key signs each channel of the mesh (OFFEN-PLAN 6.3b): the mesh asks the account
//! service, which holds the key, to sign the channel's handshake hash, and sends the signature on
//! that channel.

use super::{MeshService, CALL_TIME};
use ultar_bus::messages::account_service::MeshProof;
use ultar_service::log::{Level, Record};
use ultar_svckit::Bus;

impl MeshService {
    /// Asks the account service to sign the handshake hash of the channel to `peer` with the
    /// device key, and sends the signature on that channel (6.3b). Without an answer nothing is
    /// sent: a device that keeps this device's channels signed refuses the channel until the
    /// signature comes; the node asks again (`Node::sign_again`).
    pub(super) fn prove(&mut self, peer: String, hash: [u8; 32], bus: &Bus<'_, Self>) {
        let asked = MeshProof {
            hash: hash.iter().map(|b| format!("{b:02x}")).collect(),
        };
        let unsigned = |peer: &str| {
            Record::new(Level::Warn, "mesh.channel_unsigned").id_or_invalid("peer", peer)
        };
        let to = peer.clone();
        let started = bus.later(move |client| {
            let proof = client
                .call(&asked, CALL_TIME)
                .map(|r| r.proof)
                .unwrap_or_default();
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                if proof.is_empty() {
                    bus.log(unsigned(&peer));
                }
                let _ = service.runtime.prove(&peer, &hash, &proof);
            })
        });
        if !started {
            bus.log(unsigned(&to));
        }
    }
}
