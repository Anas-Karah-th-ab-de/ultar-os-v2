//! Where a device comes from: the certificate of a KM device (OFFEN-PLAN 7.17;
//! `docs/archiv/DEVICE-IDENTITY.md` §12 "Manufacturer certificate").
//!
//! Three signatures, all Ed25519, each over a label of its own and fields of fixed or stated
//! length: the KM root (offline) certifies the key of one production line for one model, a range
//! of running numbers and a time; the line certifies one device key together with its serial
//! number; the device proves that it holds that key. The device key is derived from the bytes only
//! its TPM holds ([`crate::rest`]), so nothing secret is stored for it, it survives "erase
//! everything", and a certificate copied to another machine is worth nothing there.
//!
//! Here: the statements and their check, and the device's side. The root's and the line's side:
//! `tools/fertigung`.

use crate::anchors::{hex, unhex};
use crate::rest::TpmKey;
use crate::serial::SerialNumber;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use std::fmt;
use std::str::{FromStr, Split};

const LINE: &str = "ultar-km-line-v1";
const DEVICE: &str = "ultar-km-device-v1";
const REQUEST: &str = "ultar-km-request-v1";
const PROOF: &str = "ultar-km-proof-v1";
/// Longest text read as a certificate or a request.
const MAX_TEXT: usize = 2048;

/// An Ed25519 public key.
pub type Key = [u8; 32];

/// What the root allows a production line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The line's public key.
    pub key: Key,
    /// The one model it makes (`KM1`).
    pub model: String,
    /// Its running numbers, both included.
    pub numbers: (u32, u32),
    /// When it may sign, in Unix seconds, both included.
    pub time: (u64, u64),
}

/// A checked certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate {
    /// The device's serial number.
    pub serial: SerialNumber,
    /// The device's public key.
    pub key: Key,
    /// When the line signed, in Unix seconds.
    pub made: u64,
}

/// Why a certificate, a request or a proof does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Not the text this program writes.
    Form,
    /// No root of this system signed the line's statement.
    Root,
    /// The line did not sign this device's statement, or a proof is not the device's.
    Signature,
    /// The line may not give this model, number or time.
    Range,
    /// The certificate belongs to another machine.
    OtherDevice,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Refusal::Form => "not a certificate of a KM device",
            Refusal::Root => "not signed by a KM root of this system",
            Refusal::Signature => "signature does not hold",
            Refusal::Range => "outside of what the root allowed this production line",
            Refusal::OtherDevice => "belongs to another device",
        })
    }
}

impl std::error::Error for Refusal {}

/// `label ‖ 0 ‖ fields`, a text field with its length in front.
fn statement(label: &str, fields: &[&[u8]]) -> Vec<u8> {
    let mut out = label.as_bytes().to_vec();
    out.push(0);
    fields.iter().for_each(|f| out.extend_from_slice(f));
    out
}

fn text(value: &str) -> Vec<u8> {
    let mut out = (value.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(value.as_bytes());
    out
}

impl Line {
    /// What the root signs.
    fn message(&self) -> Vec<u8> {
        let (from, until) = self.numbers;
        let (begins, ends) = self.time;
        statement(
            LINE,
            &[
                &self.key,
                &text(&self.model),
                &from.to_be_bytes(),
                &until.to_be_bytes(),
                &begins.to_be_bytes(),
                &ends.to_be_bytes(),
            ],
        )
    }

    /// The line's statement, signed by the root (`sign`: Ed25519 over the bytes it gets).
    pub fn certify<E>(&self, sign: impl FnOnce(&[u8]) -> Result<[u8; 64], E>) -> Result<String, E> {
        let (from, until) = self.numbers;
        let (begins, ends) = self.time;
        let (key, model) = (hex(&self.key), &self.model);
        let signature = hex(&sign(&self.message())?);
        Ok(format!(
            "{LINE} {key} {model} {from} {until} {begins} {ends} {signature}"
        ))
    }

    /// Reads and checks the statement `line` against the roots.
    pub fn check(line: &str, roots: &[Key]) -> Result<Self, Refusal> {
        let mut words = words(line, LINE)?;
        let out = Self {
            key: key(words.next())?,
            model: words.next().ok_or(Refusal::Form)?.to_owned(),
            numbers: (number(words.next())?, number(words.next())?),
            time: (number(words.next())?, number(words.next())?),
        };
        let signature = signature(&mut words)?;
        let message = out.message();
        if !roots.iter().any(|root| holds(root, &message, &signature)) {
            return Err(Refusal::Root);
        }
        Ok(out)
    }

    /// Whether the line may give `serial` at `made`.
    pub fn allows(&self, serial: &SerialNumber, made: u64) -> bool {
        serial.model() == self.model
            && (self.numbers.0..=self.numbers.1).contains(&serial.number())
            && (self.time.0..=self.time.1).contains(&made)
    }
}

/// What a line signs for a device.
fn device_message(line: &Key, device: &Key, made: u64, serial: &SerialNumber) -> Vec<u8> {
    let serial = text(&serial.to_string());
    statement(DEVICE, &[line, device, &made.to_be_bytes(), &serial])
}

/// The certificate of one device: the line's own statement `line_text` and the device's, signed by
/// the line (`sign`), a line of text each.
pub fn issue<E>(
    line: &Line,
    line_text: &str,
    certificate: &Certificate,
    sign: impl FnOnce(&[u8]) -> Result<[u8; 64], E>,
) -> Result<String, E> {
    let Certificate { serial, key, made } = certificate;
    let signature = hex(&sign(&device_message(&line.key, key, *made, serial))?);
    let (line_text, key) = (line_text.trim(), hex(key));
    Ok(format!(
        "{line_text}\n{DEVICE} {serial} {key} {made} {signature}\n"
    ))
}

/// Checks a certificate down from the roots. Whether it is this machine's: [`Maker::owns`].
pub fn check(certificate: &str, roots: &[Key]) -> Result<Certificate, Refusal> {
    if certificate.len() > MAX_TEXT {
        return Err(Refusal::Form);
    }
    let (line, device) = certificate
        .trim_end()
        .split_once('\n')
        .ok_or(Refusal::Form)?;
    let line = Line::check(line, roots)?;
    let mut words = words(device, DEVICE)?;
    let serial = words
        .next()
        .and_then(SerialNumber::parse)
        .ok_or(Refusal::Form)?;
    let key = key(words.next())?;
    let made = number(words.next())?;
    let signature = signature(&mut words)?;
    let message = device_message(&line.key, &key, made, &serial);
    if !holds(&line.key, &message, &signature) {
        return Err(Refusal::Signature);
    }
    if !line.allows(&serial, made) {
        return Err(Refusal::Range);
    }
    Ok(Certificate { serial, key, made })
}

/// The device's side: a key that only the machine with this TPM can make.
pub struct Maker(SigningKey);

impl Maker {
    /// The device key of the machine with this TPM; the same after "erase everything", another one
    /// after the TPM was cleared.
    pub fn of(tpm: &TpmKey) -> Self {
        let seed = tpm.derive("ultar-km-device-key-v1");
        Self(SigningKey::from_bytes(&seed))
    }

    /// The device's public key.
    pub fn key(&self) -> Key {
        self.0.verifying_key().to_bytes()
    }

    /// What the device hands to the production line: its key, signed by itself.
    pub fn request(&self) -> String {
        let signature = self.0.sign(&statement(REQUEST, &[&self.key()]));
        let signature = hex(&signature.to_bytes());
        format!("{REQUEST} {} {signature}\n", hex(&self.key()))
    }

    /// Whether the certificate is this machine's.
    pub fn owns(&self, certificate: &Certificate) -> Result<(), Refusal> {
        (certificate.key == self.key())
            .then_some(())
            .ok_or(Refusal::OtherDevice)
    }

    /// The device's answer to somebody's `challenge`: proves that this machine holds the key.
    pub fn prove(&self, challenge: &str) -> String {
        let message = proof_message(&self.key(), challenge);
        hex(&self.0.sign(&message).to_bytes())
    }
}

/// The device key in a request, after its own signature was checked.
pub fn check_request(request: &str) -> Result<Key, Refusal> {
    if request.len() > MAX_TEXT || request.trim_end().contains('\n') {
        return Err(Refusal::Form);
    }
    let mut words = words(request.trim_end(), REQUEST)?;
    let key = key(words.next())?;
    let signature = signature(&mut words)?;
    holds(&key, &statement(REQUEST, &[&key]), &signature)
        .then_some(key)
        .ok_or(Refusal::Signature)
}

fn proof_message(key: &Key, challenge: &str) -> Vec<u8> {
    statement(PROOF, &[key, &text(challenge)])
}

/// Whether `proof` is the certified device's answer to `challenge`.
pub fn check_proof(certificate: &Certificate, challenge: &str, proof: &str) -> Result<(), Refusal> {
    let signature = signature(&mut proof.trim().split(' '))?;
    let message = proof_message(&certificate.key, challenge);
    holds(&certificate.key, &message, &signature)
        .then_some(())
        .ok_or(Refusal::Signature)
}

/// Strict Ed25519; a weak key never holds.
fn holds(key: &Key, message: &[u8], signature: &Signature) -> bool {
    VerifyingKey::from_bytes(key)
        .is_ok_and(|k| !k.is_weak() && k.verify_strict(message, signature).is_ok())
}

/// The words after the label `label`: exactly one space between them, nothing else.
fn words<'a>(line: &'a str, label: &str) -> Result<Split<'a, char>, Refusal> {
    let mut words = line.split(' ');
    (words.next() == Some(label))
        .then_some(words)
        .ok_or(Refusal::Form)
}

fn key(word: Option<&str>) -> Result<Key, Refusal> {
    word.and_then(unhex).ok_or(Refusal::Form)
}

fn number<T: FromStr>(word: Option<&str>) -> Result<T, Refusal> {
    word.and_then(|w| w.parse().ok()).ok_or(Refusal::Form)
}

/// The signature, the last word of its line.
fn signature(words: &mut Split<'_, char>) -> Result<Signature, Refusal> {
    let word = words.next().ok_or(Refusal::Form)?;
    let (r, s) = word.split_at_checked(64).ok_or(Refusal::Form)?;
    if words.next().is_some() {
        return Err(Refusal::Form);
    }
    Ok(Signature::from_components(key(Some(r))?, key(Some(s))?))
}

/// The keys of a folder of `*.ed25519` files (64 hexadecimal digits a line, `#` comments): the KM
/// roots this system knows. A missing folder means none.
pub fn roots(folder: &std::path::Path) -> Vec<Key> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let files = entries.flatten().map(|e| e.path());
    files
        .filter(|p| p.extension().is_some_and(|e| e == "ed25519"))
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .flat_map(|t| {
            t.lines()
                .filter_map(|l| unhex(l.trim()))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
#[path = "maker_tests.rs"]
mod tests;
