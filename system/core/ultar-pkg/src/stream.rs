//! Opening a package in pieces: a large package (a browser) never lies in memory.
//!
//! [`open_signed`](crate::open_signed) reads the whole payload into a buffer; a service with
//! a small memory group cannot do that for a package of several hundred megabytes. Here the
//! file is read twice through the **same open file**, each time a piece at a time:
//!
//! 1. [`open_stream`] walks the outer archive, keeps the manifest and the signature (both
//!    small and bounded), hashes the payload piece by piece and checks the signature. Nothing
//!    is unpacked – not even decompressed – before a trusted key signed these very bytes.
//! 2. [`StreamedPackage::unpack_payload`] reads the payload again, unpacks it entry by entry
//!    and hashes what it reads on the way. Only if that digest is the signed one did it
//!    unpack what was verified; otherwise (the file changed in between) it fails and the
//!    caller removes the directory, as after every failed unpacking.
//!
//! Memory: the manifest (at most [`MAX_MANIFEST`]), the signature, one piece
//! ([`StreamLimits::chunk`]) and the decompressor's window – whatever the package's size.

use crate::payload::{unpack_tar, PayloadError, PayloadLimits};
use crate::{message_of, sha256_hex, signed_manifest, Revocations, SignedManifest};
use crate::{M_MANIFEST, M_PAYLOAD, M_SIG};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Largest manifest of a streamed package.
pub const MAX_MANIFEST: u64 = 1 << 20;
/// Largest signature member (a key id and 64 bytes in base64).
const MAX_SIG: u64 = 4096;

/// How a package is read in pieces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StreamLimits {
    /// Largest package file in bytes.
    pub max_package: u64,
    /// Bytes read at once (at least 512 are used).
    pub chunk: usize,
}

impl StreamLimits {
    /// Packages up to `max_package` bytes, read 64 KiB at a time.
    pub const fn up_to(max_package: u64) -> Self {
        Self {
            max_package,
            chunk: 64 * 1024,
        }
    }

    fn piece(self) -> usize {
        self.chunk.max(512)
    }
}

/// Told how far one pass over a package got: the bytes read so far and the bytes of the
/// pass (the payload as it lies in the file). Called once per piece read.
pub type Watch<'a> = &'a mut dyn FnMut(u64, u64);

/// Hashes everything read through it and tells `watch` how far it got.
struct Hashing<'a, R> {
    inner: R,
    hash: Sha256,
    seen: u64,
    total: u64,
    watch: Watch<'a>,
}

impl<R: Read> Read for Hashing<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.hash.update(&buf[..n]);
        if n > 0 {
            self.seen += n as u64;
            (self.watch)(self.seen, self.total);
        }
        Ok(n)
    }
}

/// Where the payload lies in the package file, and its digest.
#[derive(Debug)]
struct PayloadPart {
    at: u64,
    len: u64,
    sha: String,
}

/// The parts of a package, read once: nothing of it is trusted yet.
struct Scanned {
    manifest: Vec<u8>,
    sig_blob: String,
    payload: PayloadPart,
}

/// A package whose signature was verified, with its payload still in the file.
#[derive(Debug)]
pub struct StreamedPackage {
    /// The signed manifest and who signed it.
    pub manifest: SignedManifest,
    file: File,
    payload: PayloadPart,
    piece: usize,
}

/// Reads a small member whole; `None` if it is larger than `max` or cut short.
fn small_member<R: Read>(entry: &mut tar::Entry<'_, R>, max: u64) -> Option<Vec<u8>> {
    let size = entry.size();
    if size > max {
        return None;
    }
    let mut bytes = Vec::new();
    entry.take(max).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 == size).then_some(bytes)
}

/// Hashes the payload member piece by piece; `None` if it is cut short.
fn hash_member<R: Read>(
    entry: &mut tar::Entry<'_, R>,
    piece: usize,
    watch: Watch<'_>,
) -> Option<PayloadPart> {
    let (at, len) = (entry.raw_file_position(), entry.size());
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; piece];
    let mut seen = 0u64;
    loop {
        let n = entry.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        seen += n as u64;
        watch(seen, len);
    }
    (seen == len).then(|| PayloadPart {
        at,
        len,
        sha: hex::encode(hash.finalize()),
    })
}

/// Walks the outer archive of `file` once. Every member must be a regular file and be there
/// exactly once; other members are skipped unread.
fn scan(file: &File, piece: usize, watch: Watch<'_>) -> Result<Scanned, String> {
    const DAMAGED: &str = "pkg.stream.damaged";
    let mut archive = tar::Archive::new(file);
    let (mut manifest, mut payload, mut sig) = (None, None, None);
    // raw: no long-name or pax member is taken into memory by the archive reader
    let entries = archive.entries().map_err(|e| e.to_string())?;
    for entry in entries.raw(true) {
        let mut entry = entry.map_err(|_| DAMAGED.to_string())?;
        let name = entry.path_bytes().into_owned();
        let known = [M_MANIFEST, M_PAYLOAD, M_SIG]
            .into_iter()
            .find(|m| m.as_bytes() == name.as_slice());
        let Some(member) = known else { continue };
        if !entry.header().entry_type().is_file() {
            return Err(DAMAGED.into());
        }
        let fresh = match member {
            M_MANIFEST => manifest
                .replace(small_member(&mut entry, MAX_MANIFEST).ok_or(DAMAGED)?)
                .is_none(),
            M_SIG => sig
                .replace(small_member(&mut entry, MAX_SIG).ok_or(DAMAGED)?)
                .is_none(),
            _ => payload
                .replace(hash_member(&mut entry, piece, &mut *watch).ok_or(DAMAGED)?)
                .is_none(),
        };
        if !fresh {
            return Err("pkg.stream.member_twice".into());
        }
    }
    Ok(Scanned {
        manifest: manifest.ok_or("pkg.stream.no_manifest")?,
        payload: payload.ok_or("pkg.stream.no_payload")?,
        sig_blob: String::from_utf8_lossy(&sig.ok_or("pkg.stream.no_signature")?).into_owned(),
    })
}

/// The bytes of the manifest in `uap`, **not** verified (to show what a file claims to be): the
/// walk ends there, nothing else of the package is read into memory.
pub(crate) fn unverified_manifest(uap: &Path) -> Result<Vec<u8>, String> {
    let file = File::open(uap).map_err(|e| format!("{}: {e}", uap.display()))?;
    let mut archive = tar::Archive::new(file);
    let entries = archive.entries().map_err(|e| e.to_string())?;
    for entry in entries.raw(true) {
        let mut entry = entry.map_err(|e| e.to_string())?;
        if *entry.path_bytes() == *M_MANIFEST.as_bytes() {
            return small_member(&mut entry, MAX_MANIFEST).ok_or("pkg.stream.damaged".into());
        }
    }
    Err("pkg.stream.no_manifest".into())
}

/// Opens the package `uap` piece by piece and verifies it against the keys of
/// `trusted_dirs`, in their order. Returns the index of the directory whose key signed it
/// and the package, ready for [`StreamedPackage::unpack_payload`].
pub fn open_stream(
    uap: &Path,
    trusted_dirs: &[&Path],
    limits: StreamLimits,
) -> Result<(usize, StreamedPackage), String> {
    open_stream_watched(uap, trusted_dirs, limits, &mut |_, _| {})
}

/// [`open_stream`], telling `watch` how much of the payload was hashed.
pub fn open_stream_watched(
    uap: &Path,
    trusted_dirs: &[&Path],
    limits: StreamLimits,
    watch: Watch<'_>,
) -> Result<(usize, StreamedPackage), String> {
    open_stream_revoked(uap, trusted_dirs, limits, watch, &Revocations::none())
}

/// [`open_stream_watched`], and a key that `revoked` names is refused too: the error is
/// then [`crate::revoke::REVOKED`] (a revoked key's signature is never tried against the
/// next directory).
pub fn open_stream_revoked(
    uap: &Path,
    trusted_dirs: &[&Path],
    limits: StreamLimits,
    watch: Watch<'_>,
    revoked: &Revocations,
) -> Result<(usize, StreamedPackage), String> {
    let file = File::open(uap).map_err(|e| format!("{}: {e}", uap.display()))?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > limits.max_package {
        return Err("pkg.stream.size".into());
    }
    let piece = limits.piece();
    let scanned = scan(&file, piece, watch)?;
    let msg = message_of(&sha256_hex(&scanned.manifest), &scanned.payload.sha);
    let mut refused = String::from("pkg.stream.no_keys");
    for (index, dir) in trusted_dirs.iter().enumerate() {
        match signed_manifest(
            scanned.manifest.clone(),
            &msg,
            &scanned.sig_blob,
            dir,
            revoked,
        ) {
            Ok(manifest) => {
                let package = StreamedPackage {
                    manifest,
                    file,
                    payload: scanned.payload,
                    piece,
                };
                return Ok((index, package));
            }
            Err(e) if e == crate::revoke::REVOKED => return Err(e),
            Err(e) => refused = e,
        }
    }
    Err(refused)
}

impl StreamedPackage {
    /// Size of the signed payload (compressed) in bytes.
    pub fn payload_len(&self) -> u64 {
        self.payload.len
    }

    /// The bytes the payload says it unpacks to: the length its gzip stream ends with (the
    /// archive inside, modulo 4 GiB – exact for every payload within
    /// [`PayloadLimits::APP`]). A hint for "is there room": a payload that lies about it
    /// fails while it is unpacked. `None`: too short to be a gzip stream, or not readable.
    pub fn unpacked_hint(&self) -> Option<u64> {
        use std::os::unix::fs::FileExt;
        // header (10 bytes) and trailer (checksum, length: 8 bytes) of an empty stream
        if self.payload.len < 18 {
            return None;
        }
        let mut length = [0u8; 4];
        self.file
            .read_exact_at(&mut length, self.payload.at + self.payload.len - 4)
            .ok()?;
        Some(u64::from(u32::from_le_bytes(length)))
    }

    /// Unpacks the payload into the existing, empty directory `dest`, like
    /// [`unpack_app_payload`](crate::unpack_app_payload), straight from the file.
    ///
    /// The bytes are hashed while they are unpacked: if they are not the bytes the signature
    /// covers (the file was changed after it was verified), this fails with
    /// [`PayloadError::Archive`]. On every error `dest` may hold a part: the caller removes it.
    pub fn unpack_payload(
        &mut self,
        dest: &Path,
        limits: PayloadLimits,
    ) -> Result<(), PayloadError> {
        self.unpack_payload_watched(dest, limits, &mut |_, _| {})
    }

    /// [`Self::unpack_payload`], telling `watch` how much of the payload was read.
    pub fn unpack_payload_watched(
        &mut self,
        dest: &Path,
        limits: PayloadLimits,
        watch: Watch<'_>,
    ) -> Result<(), PayloadError> {
        self.file
            .seek(SeekFrom::Start(self.payload.at))
            .map_err(|_| PayloadError::Io)?;
        let hashing = Hashing {
            inner: (&self.file).take(self.payload.len),
            hash: Sha256::new(),
            seen: 0,
            total: self.payload.len,
            watch,
        };
        let buffered = BufReader::with_capacity(self.piece, hashing);
        let mut gz = flate2::bufread::GzDecoder::new(buffered);
        unpack_tar(&mut gz, dest, limits)?;
        // what follows the archive's end belongs to the signed bytes too
        let mut rest = gz.into_inner().into_inner();
        let mut buf = vec![0u8; self.piece];
        while rest.read(&mut buf).map_err(|_| PayloadError::Archive)? > 0 {}
        if hex::encode(rest.hash.finalize()) != self.payload.sha {
            return Err(PayloadError::Archive);
        }
        Ok(())
    }
}
