//! A publisher's new key (OFFEN-PLAN 2.7): the old key signs that the new one takes over.
//!
//! An app is its id **and** the key that signed it: a package of another key does not take over
//! an installed app or its data. A publisher who changes the key says so with a *hand-over*:
//!
//! ```text
//! ultar-key-handover 1
//! publisher=<name>              (as the publisher's key files are named: acme.ed25519)
//! from=<hex public key>         (signed the apps so far)
//! to=<hex public key>           (signs them from now on)
//! signature=<base64>
//! ```
//!
//! signed **by the old key** over `"ultar-key-handover-v1\n" + hex(sha256(first four lines)) +
//! "\n"`. It lies beside the publisher's keys as `<name>.handover` ([`SUFFIX`]), several one after
//! the other in one file. Without one, the app of the new key is another app.
//!
//! * A hand-over makes no key trusted: the new key has to be one of the publisher's trusted keys
//!   like every other, and its package has to verify against it. It only says that two keys are
//!   one signer – in one direction, the old key gets nothing back.
//! * It counts also when the old key is revoked by now: that is what a publisher does after
//!   the change, and an app whose signer is revoked only starts again with an update of the new
//!   key. Who stole the old key gains nothing by it, because of the first rule.
//! * Several changes in a row lead from the first key to the last ([`leads`]).

use crate::{key_fingerprint, load_signing, load_verifying, sha256_hex};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ed25519_dalek::{Signature, Signer, VerifyingKey};
use std::path::Path;

/// Prefix of the signed message; keeps hand-overs out of the package and list domains.
pub const MAGIC: &str = "ultar-key-handover-v1";
/// First line of a hand-over.
pub const HEADER: &str = "ultar-key-handover 1";
/// The ending of a file with hand-overs, beside the publisher's keys.
pub const SUFFIX: &str = "handover";
/// Largest file read.
const MAX_FILE: u64 = 64 * 1024;
/// Most changes in a row that are followed.
const MAX_STEPS: usize = 32;
/// Lines of one hand-over.
const LINES: usize = 5;

/// One verified hand-over: the full identities ([`crate::key_fingerprint`]) of both keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handover {
    /// The publisher both keys belong to.
    pub publisher: String,
    /// The key that signed the apps so far, and this hand-over.
    pub from: String,
    /// The key that signs them from now on.
    pub to: String,
}

fn body(publisher: &str, from: &VerifyingKey, to: &VerifyingKey) -> String {
    let (from, to) = (hex::encode(from.to_bytes()), hex::encode(to.to_bytes()));
    format!("{HEADER}\npublisher={publisher}\nfrom={from}\nto={to}\n")
}

fn message(body: &str) -> Vec<u8> {
    format!("{MAGIC}\n{}\n", sha256_hex(body.as_bytes())).into_bytes()
}

/// The hand-over of `publisher` from the private key `old` to the public key `new` (both hex, as
/// `upkg-keygen` writes them).
pub fn sign(publisher: &str, old: &str, new: &str) -> Result<String, String> {
    let name_ok = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    if publisher.is_empty() || !publisher.bytes().all(name_ok) {
        return Err(format!("Herausgeber „{publisher}“: nur a-z, 0-9 und -"));
    }
    let old = load_signing(old)?;
    let new = load_verifying(new).ok_or("neuer öffentlicher Schlüssel: 64 Hex-Ziffern")?;
    if old.verifying_key() == new {
        return Err("alter und neuer Schlüssel sind derselbe".into());
    }
    let body = body(publisher, &old.verifying_key(), &new);
    let signature = B64.encode(old.sign(&message(&body)).to_bytes());
    Ok(format!("{body}signature={signature}\n"))
}

/// The hand-overs in `text`; what does not verify is left out.
pub fn read(text: &str) -> Vec<Handover> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let starts = lines.iter().enumerate().filter(|(_, l)| **l == HEADER);
    let of = |(at, _)| verified(lines.get(at..at + LINES)?);
    starts.filter_map(of).collect()
}

/// The hand-over in the five lines of one, if the old key signed exactly this.
fn verified(lines: &[&str]) -> Option<Handover> {
    let value = |n: usize, key: &str| lines[n].strip_prefix(key)?.strip_prefix('=');
    let publisher = value(1, "publisher")?;
    let from = load_verifying(value(2, "from")?)?;
    let to = load_verifying(value(3, "to")?)?;
    let signature = B64.decode(value(4, "signature")?).ok()?;
    let signature = Signature::from_bytes(signature.as_slice().try_into().ok()?);
    let message = message(&body(publisher, &from, &to));
    from.verify_strict(&message, &signature).ok()?;
    Some(Handover {
        publisher: publisher.to_owned(),
        from: key_fingerprint(&from),
        to: key_fingerprint(&to),
    })
}

/// The hand-overs beside the keys of `dir` (files `*.handover`; each names only the publisher
/// its file is called after).
pub fn in_dir(dir: &Path) -> Vec<Handover> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let small = std::fs::symlink_metadata(&path)
            .is_ok_and(|m| m.file_type().is_file() && m.len() <= MAX_FILE);
        if !small || path.extension().is_none_or(|e| e != SUFFIX) {
            continue;
        }
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned());
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let own = |h: &Handover| Some(&h.publisher) == name.as_ref();
        all.extend(read(&text).into_iter().filter(own));
    }
    all
}

/// Whether hand-overs of `publisher` lead from the key `from` to the key `to` (full identities;
/// `from` may be the 16 digits an old launcher kept).
pub fn leads(all: &[Handover], publisher: &str, from: &str, to: &str) -> bool {
    let mut reached = vec![from];
    for _ in 0..MAX_STEPS {
        let next = |h: &&Handover| {
            h.publisher == publisher
                && !reached.contains(&h.to.as_str())
                && reached.iter().any(|r| is_key(r, &h.from))
        };
        let Some(step) = all.iter().find(next) else {
            return false;
        };
        if step.to == to {
            return true;
        }
        reached.push(&step.to);
    }
    false
}

/// Whether `kept` (full, or 16 digits) is the key with the full identity `key`.
fn is_key(kept: &str, key: &str) -> bool {
    kept == key || (kept.len() == 16 && key.starts_with(kept))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keygen;

    fn fingerprint(public: &str) -> String {
        key_fingerprint(&load_verifying(public).unwrap())
    }

    #[test]
    fn the_old_key_says_who_comes_next_and_nobody_else() {
        let ((old, old_pub), (new, new_pub)) = (keygen(), keygen());
        let text = sign("acme", &old, &new_pub).unwrap();
        let (from, to) = (fingerprint(&old_pub), fingerprint(&new_pub));
        let all = read(&text);
        let publisher = "acme".to_owned();
        let (f, t) = (from.clone(), to.clone());
        assert_eq!(
            all,
            [Handover {
                publisher,
                from: f,
                to: t
            }]
        );
        assert!(leads(&all, "acme", &from, &to));
        assert!(leads(&all, "acme", &from[..16], &to), "an old state file");
        assert!(!leads(&all, "acme", &to, &from), "one direction");
        assert!(!leads(&all, "other", &from, &to), "another publisher");
        assert!(!leads(&all, "acme", &from[..8], &to));
        // the new key cannot take over by itself, and nothing may be changed afterwards
        let taken = sign("acme", &new, &old_pub).unwrap();
        assert!(!leads(&read(&taken), "acme", &from, &to));
        let (_, third) = keygen();
        for forged in [
            text.replace("publisher=acme", "publisher=other"),
            text.replace(&new_pub, &third),
            text.replace("signature=", "signature=A"),
            text.replace("handover 1", "handover 2"),
            text.lines().take(4).collect::<Vec<_>>().join("\n"),
        ] {
            assert_eq!(read(&forged), [], "{forged}");
        }
        assert!(sign("acme", &old, &old_pub).is_err());
        assert!(sign("Acme", &old, &new_pub).is_err());
        assert!(sign("acme", &old, "zz").is_err());
    }

    #[test]
    fn several_changes_in_a_row_and_a_circle() {
        let keys: Vec<_> = (0..4).map(|_| keygen()).collect();
        let step = |a: usize, b: usize| sign("acme", &keys[a].0, &keys[b].1).unwrap();
        // in any order, with other things in the file
        let text = format!("# keys\n{}\n{}{}", step(1, 2), step(0, 1), step(2, 0));
        let all = read(&text);
        assert_eq!(all.len(), 3);
        let id = |n: usize| fingerprint(&keys[n].1);
        assert!(leads(&all, "acme", &id(0), &id(2)));
        assert!(!leads(&all, "acme", &id(0), &id(3)), "never reached");
    }

    #[test]
    fn a_file_speaks_only_for_the_publisher_it_is_named_after() {
        let dir = tempfile::tempdir().unwrap();
        let ((old, _), (_, new_pub)) = (keygen(), keygen());
        let text = sign("acme", &old, &new_pub).unwrap();
        for name in ["other.handover", "acme.txt", "acme.handover"] {
            std::fs::write(dir.path().join(name), &text).unwrap();
        }
        assert_eq!(in_dir(dir.path()).len(), 1);
        // beside the keys it is no key and revokes none
        assert!(crate::trusted_fingerprints(dir.path()).is_empty());
        assert!(in_dir(Path::new("/nowhere")).is_empty());
    }
}
