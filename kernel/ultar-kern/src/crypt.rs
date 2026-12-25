//! Encrypted data partition (LUKS2, `aes-xts-plain64`, 512-byte sectors).
//!
//! The kernel only decrypts: it never sees the passphrase and does not parse LUKS2 metadata.
//! At start [`crate::fs::mount`] finds `ultar-data` with a LUKS2 header and reports it here
//! ([`found`]); `/data` stays unmounted, the partition is offered read only as
//! `/dev/ultar/part/ultar-data` (the header for userspace) and `/sys/kernel/ultar/crypt` reads
//! `locked`. `ultar-luks unlock` (system/core/ultar-luks) opens the header with the passphrase
//! and writes `open <data offset in bytes> <master key, 128 hex digits>` to that file (root
//! with the raw-device right only). The kernel then registers a mapped block device over the
//! data segment and mounts it as `/data` – only if it holds an ext4 file system, so a wrong
//! key is refused (`EKEYREJECTED`) instead of being mounted.
//!
//! Checksum per block (P3.6, decision of the owner 2026-12-21): a data segment that starts with a valid
//! `ultar-integritaet` head (`ULTINT01`, MAC with a key derived from the master key) is read and written
//! through that crate – an HMAC-SHA256 mark per sector in sectors of their own between the data; a
//! sector whose mark does not match is not handed to the file system (`EIO`), the kernel log names it
//! and `/proc/ultar/integritaet` counts it. A segment without the head is mapped as before; one with
//! the mark of a head that does not verify is refused (`EKEYREJECTED`).
//!
//! Ciphers: the processor's own instructions where it has them (`ultar-krypto-ni`: AES-NI, SHA extensions, on
//! XMM registers that the entries of the kernel save, trap.rs), else RustCrypto `aes` (software, constant-time
//! fixsliced: `--cfg aes_force_soft` in `.cargo/config.toml`), `xts-mode` and `sha2`. In software one core did
//! 24 MB/s writing and 31 MB/s reading on the G1 (24.12.2026).

use crate::driver::{BlockDev, Result, BLOCK};
use aes::cipher::{generic_array::GenericArray, KeyInit};
use aes::Aes256;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;
use ultar_integritaet::Chiffre as _;
use xts_mode::{get_tweak_default, Xts128};

const SECTOR: u64 = 512;
const EACCES: i64 = 13;
const EBUSY: i64 = 16;
const EINVAL: i64 = 22;
const EKEYREJECTED: i64 = 129;
/// The control file.
pub const CONTROL: &str = "/sys/kernel/ultar/crypt";
/// Magic and version of a LUKS2 primary header.
const LUKS2: [u8; 8] = *b"LUKS\xba\xbe\x00\x02";

/// Whether a partition starts with a LUKS2 header (`head`: its first sector).
pub fn is_luks2(head: &[u8]) -> bool {
    head.len() >= 8 && head[..8] == LUKS2
}

/// The data segment of a partition, decrypted: sector `lba` of the mapping is sector
/// `first + lba` of device `inner`, tweak `lba`.
pub struct Mapping {
    inner: usize,
    first: u64,
    sectors: u64,
    /// The key schedule; `None` after [`wipe_keys`] (power off, restart): every access fails.
    xts: Mutex<Option<Xts>>,
    /// Checksum per block (`ultar-integritaet`): `sectors` counts the usable sectors then, the data
    /// segment's own sector numbers are the crate's (head at 0).
    integ: Option<ultar_integritaet::Integritaet>,
    /// What the write path of `integ` remembers between two writes (which groups were looked at, what may
    /// still be in the device's cache). Taken with `driver::BLOCK` held, as every access here.
    stand: Mutex<ultar_integritaet::Stand<Vec<ultar_integritaet::Fach>>>,
}

/// Compartments of [`Mapping::stand`]: 1024 × 4 MiB of data (72 KiB of memory); a group that fell out
/// is read and checked again before it is written over.
const FAECHER: usize = 1024;

/// Sectors refused because their mark did not match, and the last one (`/proc/ultar/integritaet`).
static MANIPULIERT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static LETZTER: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(u64::MAX);
static INTEG_AN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// `/proc/ultar/integritaet`: `an`/`aus`, refused sectors, the last one.
pub fn integritaet_text() -> String {
    use core::sync::atomic::Ordering::Relaxed;
    let l = LETZTER.load(Relaxed);
    alloc::format!(
        "pruefsumme {}\nmanipuliert {}\nletzter {}\n",
        if INTEG_AN.load(Relaxed) { "an" } else { "aus" },
        MANIPULIERT.load(Relaxed),
        if l == u64::MAX { String::from("-") } else { alloc::format!("{l}") }
    )
}

/// The data segment as the crate sees it: sector `n` is sector `first + n` of device `dev`.
struct Segment<'a> {
    dev: &'a mut dyn BlockDev,
    /// Its place in the list of the block devices.
    disk: usize,
    first: u64,
}

impl ultar_integritaet::Platte for Segment<'_> {
    fn lesen(&mut self, sektor: u64, buf: &mut [u8]) -> core::result::Result<(), ultar_integritaet::Plattenfehler> {
        crate::diskstat::read(self.dev, self.disk, self.first + sektor, buf).map_err(|_| ultar_integritaet::Plattenfehler)
    }
    fn schreiben(&mut self, sektor: u64, buf: &[u8]) -> core::result::Result<(), ultar_integritaet::Plattenfehler> {
        crate::diskstat::write(self.dev, self.disk, self.first + sektor, buf).map_err(|_| ultar_integritaet::Plattenfehler)
    }
    fn schreiben_viele(&mut self, stuecke: &[(u64, &[u8])]) -> core::result::Result<(), ultar_integritaet::Plattenfehler> {
        crate::diskstat::write_many(self.dev, self.disk, self.first, stuecke).map_err(|_| ultar_integritaet::Plattenfehler)
    }
    fn sichern(&mut self) -> core::result::Result<(), ultar_integritaet::Plattenfehler> {
        crate::diskstat::flush(self.dev, self.disk).map_err(|_| ultar_integritaet::Plattenfehler)
    }
}

/// The data sectors' cipher (`lba` is the tweak; `ultar-integritaet` adds its offset to the sector number).
enum Xts {
    /// With the processor's AES instructions.
    Ni(Box<ultar_krypto_ni::Xts>),
    Soft(Box<Xts128<Aes256>>),
}

impl Xts {
    fn new(key: &[u8; 64]) -> Xts {
        if let Some(x) = ultar_krypto_ni::Xts::neu(key) {
            return Xts::Ni(Box::new(x));
        }
        let aes = |k: &[u8]| Aes256::new(GenericArray::from_slice(k));
        Xts::Soft(Box::new(Xts128::new(aes(&key[..32]), aes(&key[32..]))))
    }
}

impl ultar_integritaet::Chiffre for Xts {
    fn verschluesseln(&self, lba: u64, buf: &mut [u8]) {
        match self {
            Xts::Ni(x) => x.verschluesseln(lba, buf),
            Xts::Soft(x) => x.encrypt_area(buf, SECTOR as usize, u128::from(lba), get_tweak_default),
        }
    }
    fn entschluesseln(&self, lba: u64, buf: &mut [u8]) {
        match self {
            Xts::Ni(x) => x.entschluesseln(lba, buf),
            Xts::Soft(x) => x.decrypt_area(buf, SECTOR as usize, u128::from(lba), get_tweak_default),
        }
    }
}

fn integ_error(e: ultar_integritaet::Fehler) -> String {
    use core::sync::atomic::Ordering::Relaxed;
    match e {
        ultar_integritaet::Fehler::Manipuliert(lba) => {
            MANIPULIERT.fetch_add(1, Relaxed);
            LETZTER.store(lba, Relaxed);
            crate::kprintln!("[integritaet] /data: Block {lba} veraendert (Pruefsumme stimmt nicht) - nicht gelesen");
            String::from("integrity: block changed")
        }
        ultar_integritaet::Fehler::Platte => String::from("device error"),
        ultar_integritaet::Fehler::Ausserhalb => String::from("outside the encrypted area"),
        ultar_integritaet::Fehler::Zwischenspeicher => String::from("no memory"),
    }
}

/// Every mapping made, for [`wipe_keys`].
static MAPPINGS: Mutex<Vec<Arc<Mapping>>> = Mutex::new(Vec::new());

/// Power off and restart: the key schedules are overwritten (both ciphers clear them on drop) before the machine goes down; a cold-boot reader finds no key.
pub fn wipe_keys() {
    crate::crypt_laufwerk::wipe_keys();
    // never wait at shutdown: a lock still held elsewhere is skipped
    if let Some(mut s) = SEALED.try_lock() {
        if let Some(mut p) = s.payload.take() {
            wipe(&mut p);
        }
    }
    if let Some(maps) = MAPPINGS.try_lock() {
        for m in maps.iter() {
            if let Some(mut xts) = m.xts.try_lock() {
                xts.take();
            }
        }
    }
}

/// Overwrites `bytes` (a buffer that held key material).
pub fn wipe(bytes: &mut [u8]) {
    bytes.fill(0);
    // SAFETY: no instruction at all; the compiler must take it for one that reads the bytes, so it cannot leave
    // the clearing out.
    unsafe { core::arch::asm!("/* {0} */", in(reg) bytes.as_ptr(), options(nostack, preserves_flags, readonly)) };
}

/// The buffer between the file system and the disk for one read or write. Charged to the kernel, not to
/// the process: the writer of a file may stand right below its group's `memory.max` with the file itself
/// (the update service, 96 MiB, with a 64 MiB piece of a bundle), and a refused buffer was an `EIO` for a
/// disk with room – no update could be downloaded on an encrypted device (life cycle test 2026-12-23,
/// docs/archiv/integration/kernel-memory-groups.md). Bounded: the block device list is locked for the whole
/// access, so there is one at a time, of the size of one transfer of the file system.
pub fn buffer(len: usize) -> Option<Vec<u8>> {
    crate::heap::kernel(|| crate::mem::try_vec(len))
}

impl Mapping {
    /// The block device this one lies on.
    pub fn disk(&self) -> usize {
        self.inner
    }
    fn place(&self, lba: u64, len: usize) -> Result<u64> {
        let n = len as u64 / SECTOR;
        if !(len as u64).is_multiple_of(SECTOR) || lba.checked_add(n).is_none_or(|end| end > self.sectors) {
            return Err(String::from("outside the encrypted area"));
        }
        Ok(self.first + lba)
    }

    pub fn read(&self, bl: &mut [Box<dyn BlockDev>], lba: u64, buf: &mut [u8]) -> Result<()> {
        self.checked(bl, lba, buf)?.map_err(integ_error)
    }

    /// See [`crate::driver::read_torn`].
    pub fn read_torn(&self, bl: &mut [Box<dyn BlockDev>], lba: u64, buf: &mut [u8]) -> Result<bool> {
        match self.checked(bl, lba, buf)? {
            Ok(()) => Ok(true),
            Err(ultar_integritaet::Fehler::Manipuliert(_)) => Ok(false),
            Err(e) => Err(integ_error(e)),
        }
    }

    /// Reads and decrypts; the inner answer is that of the checksums, if the segment has them.
    fn checked(&self, bl: &mut [Box<dyn BlockDev>], lba: u64, buf: &mut [u8]) -> Result<core::result::Result<(), ultar_integritaet::Fehler>> {
        if let Some(integ) = &self.integ {
            let dev = bl.get_mut(self.inner).ok_or_else(|| String::from("device gone"))?;
            let xts = self.xts.lock();
            let xts = xts.as_ref().ok_or_else(|| String::from("keys wiped"))?;
            // room to read data and marks in one piece; refused memory only costs more commands
            let mut scratch = buffer(ultar_integritaet::platz_lesen(lba, buf.len() as u64 / SECTOR)).unwrap_or_default();
            return Ok(integ.lesen(&mut Segment { dev: dev.as_mut(), disk: self.inner, first: self.first }, xts, lba, buf, &mut scratch));
        }
        let at = self.place(lba, buf.len())?;
        let dev = bl.get_mut(self.inner).ok_or_else(|| String::from("device gone"))?;
        crate::diskstat::read(dev.as_mut(), self.inner, at, buf)?;
        let xts = self.xts.lock();
        let xts = xts.as_ref().ok_or_else(|| String::from("keys wiped"))?;
        xts.entschluesseln(lba, buf);
        Ok(Ok(()))
    }

    /// Writes the sectors from `lba` on; `new`: see [`crate::driver::write_new`].
    pub fn write(&self, bl: &mut [Box<dyn BlockDev>], lba: u64, data: &[u8], new: bool) -> Result<()> {
        if let Some(integ) = &self.integ {
            // marks, flush, data (and the other way round for a sector never written): after a power cut every
            // sector reads, whatever the disk made durable (7.34 c). Less memory only costs more flushes. New ones
            // go out in one piece without any.
            let room = ultar_integritaet::platz_schreiben(lba, data.len() as u64 / SECTOR);
            let mut scratch = buffer(room).or_else(|| buffer(ultar_integritaet::PLATZ_MIN)).ok_or_else(|| String::from("no memory"))?;
            let dev = bl.get_mut(self.inner).ok_or_else(|| String::from("device gone"))?;
            let xts = self.xts.lock();
            let xts = xts.as_ref().ok_or_else(|| String::from("keys wiped"))?;
            let (mut to, mut stand) = (Segment { dev: dev.as_mut(), disk: self.inner, first: self.first }, self.stand.lock());
            let r = if new {
                integ.schreiben_neu(&mut to, xts, lba, data, &mut scratch, &mut stand)
            } else {
                integ.schreiben(&mut to, xts, lba, data, &mut scratch, &mut stand)
            };
            wipe(&mut scratch);
            return r.map_err(integ_error);
        }
        let at = self.place(lba, data.len())?;
        let mut sealed = buffer(data.len()).ok_or_else(|| String::from("no memory"))?;
        sealed.copy_from_slice(data);
        {
            let xts = self.xts.lock();
            let xts = xts.as_ref().ok_or_else(|| String::from("keys wiped"))?;
            xts.verschluesseln(lba, &mut sealed);
        }
        let dev = bl.get_mut(self.inner).ok_or_else(|| String::from("device gone"))?;
        crate::diskstat::write(dev.as_mut(), self.inner, at, &sealed)
    }

    pub fn flush(&self, bl: &mut [Box<dyn BlockDev>]) -> Result<()> {
        let dev = bl.get_mut(self.inner).ok_or_else(|| String::from("device gone"))?;
        crate::diskstat::flush(dev.as_mut(), self.inner)?;
        self.stand.lock().gesichert();
        Ok(())
    }
}

/// The name of the mapped device in the block device list.
pub const NAME: &str = "ultar-data-crypt";

/// The mapped device in the block device list ([`NAME`]).
struct CryptDev(Arc<Mapping>);

impl BlockDev for CryptDev {
    fn name(&self) -> String {
        String::from(NAME)
    }
    fn sectors(&self) -> u64 {
        self.0.sectors
    }
    fn read(&mut self, _lba: u64, _buf: &mut [u8]) -> Result<()> {
        Err(String::from("mapped device: read through driver::read_dev"))
    }
    fn mapping(&self) -> Option<Arc<Mapping>> {
        Some(self.0.clone())
    }
}

/// Left in the list when a refused mapping is not the last entry any more.
struct Gone;

impl BlockDev for Gone {
    fn name(&self) -> String {
        String::from("ultar-data-refused")
    }
    fn sectors(&self) -> u64 {
        0
    }
    fn read(&mut self, _lba: u64, _buf: &mut [u8]) -> Result<()> {
        Err(String::from("refused mapping"))
    }
}

#[derive(Clone, Copy)]
struct Locked {
    disk: usize,
    first: u64,
    sectors: u64,
}

enum State {
    None,
    Locked(Locked),
    /// A key is being tried (reads as `locked`).
    Opening,
    Open,
}

static STATE: Mutex<State> = Mutex::new(State::None);

/// VS-1: what the loader said about the TPM-sealed key (`ultar_slots::seal`), and the key itself until
/// the data partition is found (then used once and wiped).
struct Sealed {
    state: ultar_slots::seal::State,
    payload: Option<[u8; ultar_slots::seal::PAYLOAD_LEN]>,
    tpm: bool,
}

static SEALED: Mutex<Sealed> = Mutex::new(Sealed { state: ultar_slots::seal::State::None, payload: None, tpm: false });

/// Firmware phase (`efi_main`): the loader's handoff (`None`: the loader gave none – an installation
/// medium, an older loader) and whether the firmware has a TPM.
pub fn take_handoff(handoff: Option<&[u8]>, tpm: bool) {
    let mut s = SEALED.lock();
    s.tpm = tpm;
    if let Some((state, payload)) = handoff.and_then(ultar_slots::seal::handoff_decode) {
        s.state = state;
        s.payload = (state == ultar_slots::seal::State::Key).then_some(payload);
    }
}

/// Whether the firmware offered a TPM to the loader (EFI_TCG2_PROTOCOL found at start).
pub fn tpm_present() -> bool {
    SEALED.lock().tpm
}

/// Contents of `/sys/kernel/ultar/seal`: the loader's word (`none`, `key`, `changed`, `tpm-locked`,
/// `wrong-pin`, `tpm-failed`, `rejected` when the sealed key did not open the partition) and `tpm` or
/// `no-tpm`.
pub fn seal_status() -> String {
    let s = SEALED.lock();
    let word = if s.state == ultar_slots::seal::State::Key && s.payload.is_none() && !matches!(*STATE.lock(), State::Open) {
        "rejected"
    } else {
        s.state.word()
    };
    alloc::format!("{word} {}", if s.tpm { "tpm" } else { "no-tpm" })
}

/// `fs::mount`: the data partition (`first`, `sectors` on `disk`) is encrypted.
pub fn found(disk: usize, first: u64, sectors: u64) {
    let l = Locked { disk, first, sectors };
    *STATE.lock() = State::Locked(l);
    crate::rawpart::add_data(disk, first, sectors);
    // VS-1: the key the loader read from the TPM opens it at once; used once, then wiped
    let payload = SEALED.lock().payload.take();
    if let Some(mut p) = payload {
        let off = u64::from_le_bytes([p[0], p[1], p[2], p[3], p[4], p[5], p[6], p[7]]);
        let mut key = [0u8; 64];
        key.copy_from_slice(&p[8..]);
        wipe(&mut p);
        *STATE.lock() = State::Opening;
        let r = crate::heap::kernel(|| open_key(l, off, &mut key));
        wipe(&mut key);
        *STATE.lock() = if r.is_ok() { State::Open } else { State::Locked(l) };
        if r.is_ok() {
            crate::kprintln!("[crypt] ultar-data opened with the key sealed in the TPM");
            return;
        }
        crate::kprintln!("[crypt] the TPM-sealed key does not open ultar-data");
    }
    crate::kprintln!("[crypt] ultar-data is encrypted (LUKS2): /data waits for the passphrase");
}

/// Contents of the control file.
pub fn status() -> &'static str {
    match *STATE.lock() {
        State::None => "none",
        State::Locked(_) | State::Opening => "locked",
        State::Open => "open",
    }
}

pub fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}


/// `open <offset> <hex key>`: maps the data segment and mounts it as `/data`.
pub fn control(text: &str) -> core::result::Result<(), i64> {
    if crate::cred::current().euid() != 0 {
        return Err(-EACCES);
    }
    let mut words = text.split_ascii_whitespace();
    let (Some("open"), Some(off), Some(hex), None) = (words.next(), words.next(), words.next(), words.next()) else {
        return Err(-EINVAL);
    };
    // one opener at a time: the state says "opening" until the mapping is mounted or refused
    let l = {
        let mut s = STATE.lock();
        let State::Locked(l) = *s else { return Err(-EBUSY) };
        *s = State::Opening;
        l
    };
    // the mapping, the device entry and the mount outlive the caller: kernel memory
    let r = crate::heap::kernel(|| open(l, off, hex));
    *STATE.lock() = if r.is_ok() { State::Open } else { State::Locked(l) };
    r
}

fn open(l: Locked, off: &str, hex: &str) -> core::result::Result<(), i64> {
    let off: u64 = off.parse().map_err(|_| -EINVAL)?;
    if !off.is_multiple_of(SECTOR) || off / SECTOR >= l.sectors || hex.len() != 128 {
        return Err(-EINVAL);
    }
    let mut key = [0u8; 64];
    for (i, pair) in hex.as_bytes().chunks(2).enumerate() {
        match (nibble(pair[0]), nibble(pair[1])) {
            (Some(a), Some(b)) => key[i] = a << 4 | b,
            _ => {
                wipe(&mut key[..]);
                return Err(-EINVAL);
            }
        }
    }
    let r = open_key(l, off, &mut key);
    wipe(&mut key[..]);
    r
}

/// Maps the data segment at byte `off` with `key` (wiped here) and mounts it as `/data`.
fn open_key(l: Locked, off: u64, key: &mut [u8; 64]) -> core::result::Result<(), i64> {
    if !off.is_multiple_of(SECTOR) || off / SECTOR >= l.sectors {
        wipe(&mut key[..]);
        return Err(-EINVAL);
    }
    let xts = Xts::new(key);
    let sha = ultar_krypto_ni::sha256();
    let marken = ultar_integritaet::Schluessel::ableiten(&key[..]);
    let marken = if let Some(f) = sha { marken.mit(f) } else { marken };
    crate::kprintln!("[crypt] /data: AES {}, SHA-256 {}", if matches!(xts, Xts::Ni(_)) { "AES-NI" } else { "software" }, if sha.is_some() { "SHA-NI" } else { "software" });
    wipe(&mut key[..]);
    let (first, physical) = (l.first + off / SECTOR, l.sectors - off / SECTOR);
    // checksum per block: a valid head in the segment's first sector switches it on; the mark of a
    // head that does not verify (changed, or another key) is refused rather than read without checks
    let integ = {
        let mut head = [0u8; SECTOR as usize];
        let mut bl = BLOCK.lock();
        let dev = bl.get_mut(l.disk).ok_or(-EINVAL)?;
        dev.read(first, &mut head).map_err(|_| -EINVAL)?;
        if ultar_integritaet::hat_kennung(&head) {
            match ultar_integritaet::kopf_pruefen(&marken, &head) {
                Some(k) if k.logisch <= ultar_integritaet::nutzbar(physical) => Some(ultar_integritaet::Integritaet::oeffnen(marken, k)),
                _ => {
                    crate::kprintln!("[integritaet] Kopf der Pruefsummen ungueltig (veraendert oder falscher Schluessel) - /data nicht geoeffnet");
                    return Err(-EKEYREJECTED);
                }
            }
        } else {
            None
        }
    };
    let sectors = integ.as_ref().map_or(physical, |i| i.sektoren());
    INTEG_AN.store(integ.is_some(), core::sync::atomic::Ordering::Relaxed);
    let faecher = alloc::vec![ultar_integritaet::Fach::default(); if integ.is_some() { FAECHER } else { 0 }];
    let map = Arc::new(Mapping { inner: l.disk, first, sectors, xts: Mutex::new(Some(xts)), integ, stand: Mutex::new(ultar_integritaet::Stand::neu(faecher)) });
    let keep = map.clone();
    let index = {
        let mut bl = BLOCK.lock();
        if bl.get(l.disk).is_none_or(|d| d.sector_size() != SECTOR as usize) {
            return Err(-EINVAL);
        }
        bl.push(Box::new(CryptDev(map)));
        bl.len() - 1
    };
    let Some(fs) = crate::ext4::Ext4::probe(index, 0) else {
        let mut bl = BLOCK.lock();
        if bl.len() == index + 1 {
            bl.pop();
        } else {
            bl[index] = Box::new(Gone);
        }
        crate::kprintln!("[crypt] key refused: no ext4 file system behind it");
        return Err(-EKEYREJECTED);
    };
    MAPPINGS.lock().push(keep);
    crate::rawpart::remove_data();
    crate::fs::attach_data(fs);
    Ok(())
}
