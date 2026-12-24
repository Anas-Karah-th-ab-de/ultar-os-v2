//! Signing without the service: `ext:` in place of the socket path answers the same request lines
//! here, with the key of the same role held by the signer program in `ULTAR_SIGNER` (a key service:
//! AWS KMS in the GitHub delivery, `docs/archiv/integration/delivery.md`). The messages are built by
//! [`Request::message`] exactly as the service builds them – the publish scripts and the devices see
//! no difference. No rate limit and no audit file here: the key service logs every use (CloudTrail).

use crate::error::SignError;
use crate::keys;
use crate::request::{Request, RELEASE_NAMESPACE};
use crate::sshsig;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};

/// Socket argument that selects the signer program instead of the service.
pub const EXT: &str = "ext:";

/// The answer the service would give to `line` (text after `ok `).
pub fn answer(line: &str) -> Result<String, SignError> {
    let req = Request::parse(line)?;
    let role = req.role();
    let key = ultar_signer::External::open(role.name())
        .map_err(|e| SignError::Refused(format!("signer: {e}")))?;
    let public = VerifyingKey::from_bytes(&key.public()).map_err(|_| SignError::Protocol)?;
    let Some(message) = req.message() else {
        return Ok(hex::encode(public.as_bytes()));
    };
    let sig = key
        .sign(&message)
        .map_err(|e| SignError::Refused(format!("signer: {e}")))?;
    let kid = keys::key_id(&public);
    Ok(match req {
        Request::Release { .. } => format!(
            "{kid} {}",
            B64.encode(sshsig::armor(
                &public,
                RELEASE_NAMESPACE,
                &Signature::from_bytes(&sig)
            ))
        ),
        _ => format!("{kid} {}", B64.encode(sig)),
    })
}
