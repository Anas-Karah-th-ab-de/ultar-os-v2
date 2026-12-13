use super::*;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command};

#[test]
fn commands_fit_and_carry_their_size() {
    let pin = [b'9'; PIN_MAX];
    let policy = [1u8; 32];
    for c in [
        pcr_read(),
        read_public(),
        undefine(),
        define(&pin, &policy),
        start_policy_session(&[2; 16]),
        policy_pcr(0x0300_0000),
        policy_password(0x0300_0000),
        flush(0x0300_0000),
        write(0x0300_0000, &pin, &[3; PAYLOAD_LEN]),
        read(0x0300_0000, &pin),
        read_lock(0x0300_0000, &pin),
    ] {
        let b = c.bytes();
        assert!(b.len() < BUF);
        assert_eq!(
            u32::from_be_bytes(b[2..6].try_into().unwrap()) as usize,
            b.len()
        );
    }
}

#[test]
fn refusals() {
    assert_eq!(refusal(0x921), Refusal::Locked);
    assert_eq!(refusal(0x98E), Refusal::WrongPin);
    assert_eq!(refusal(0x99D), Refusal::Policy);
    assert_eq!(refusal(0x28B), Refusal::Missing);
    assert_eq!(refusal(0x148), Refusal::Other(0x148));
}

#[test]
fn policy_changes_with_every_pcr() {
    let base = [[0u8; 32]; 4];
    let d0 = policy_digest(&base);
    for i in 0..4 {
        let mut p = base;
        p[i][31] = 1;
        assert_ne!(policy_digest(&p), d0);
    }
}

/// swtpm on two TCP ports (commands, control); killed on drop.
struct Swtpm {
    child: Child,
    port: u16,
}

impl Swtpm {
    fn start(dir: &std::path::Path, port: u16) -> Option<Swtpm> {
        let child = Command::new("swtpm")
            .args(["socket", "--tpm2", "--flags", "not-need-init,startup-clear"])
            .arg("--tpmstate")
            .arg(format!("dir={}", dir.display()))
            .args([
                "--server",
                &format!("type=tcp,port={port},bindaddr=127.0.0.1"),
            ])
            .args([
                "--ctrl",
                &format!("type=tcp,port={},bindaddr=127.0.0.1", port + 1),
            ])
            .spawn()
            .ok()?;
        for _ in 0..50 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return Some(Swtpm { child, port });
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        None
    }
    fn tpm(&self) -> Tcp {
        Tcp(TcpStream::connect(("127.0.0.1", self.port)).unwrap())
    }
}

impl Drop for Swtpm {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Tcp(TcpStream);

impl Tpm for Tcp {
    fn submit(&mut self, cmd: &[u8], out: &mut [u8; BUF]) -> Option<usize> {
        self.0.write_all(cmd).ok()?;
        self.0.read_exact(&mut out[..10]).ok()?;
        let n = u32::from_be_bytes(out[2..6].try_into().ok()?) as usize;
        if !(10..=BUF).contains(&n) {
            return None;
        }
        self.0.read_exact(&mut out[10..n]).ok()?;
        Some(n)
    }
}

/// `TPM2_PCR_Extend(pcr, sha256 = 0x55…)`: another program measured before the loader.
fn extend(tpm: &mut dyn Tpm, pcr: u32) {
    let mut c = Cmd::new(ST_SESSIONS, 0x182);
    c.u32(pcr)
        .auth(RS_PW, &[])
        .u32(1)
        .u16(ALG_SHA256)
        .put(&[0x55; 32]);
    let c = c.done();
    let mut out = [0u8; BUF];
    assert_eq!(send(tpm, c, &mut out).map(|_| ()), Ok(()));
}

fn typed(pin: &[u8]) -> Pin {
    let mut d = [0u8; PIN_MAX];
    d[..pin.len()].copy_from_slice(pin);
    Pin::Typed(d, pin.len())
}

/// The whole flow against a real TPM 2.0 (swtpm); skipped where swtpm is not installed.
#[test]
fn sealed_key_against_swtpm() {
    if Command::new("swtpm").arg("--version").output().is_err() {
        eprintln!("swtpm missing – sealed_key_against_swtpm skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("ultar-seal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let port = 23000 + (std::process::id() % 2000) as u16 * 2;
    let key: [u8; 64] = core::array::from_fn(|i| i as u8);
    let nonce = [7u8; 16];
    let mut got = [0u8; PAYLOAD_LEN];

    // first start: enrol, then read with the PIN
    {
        let sw = Swtpm::start(&dir, port).expect("swtpm");
        let mut t = sw.tpm();
        let mut no = |_: Ask| -> Pin { panic!("no PIN expected") };
        assert_eq!(unseal(&mut t, &nonce, &mut no, &mut got), State::None);
        let e = Enrol::new(b"482915", 16 << 20, &key).unwrap();
        enrol(&mut t, &e, &nonce).unwrap();
        let mut asked = 0;
        let mut ask = |_: Ask| {
            asked += 1;
            typed(b"482915")
        };
        assert_eq!(unseal(&mut t, &nonce, &mut ask, &mut got), State::Key);
        assert_eq!(asked, 1);
        assert_eq!(&got[..8], &(16u64 << 20).to_le_bytes());
        assert_eq!(&got[8..], &key);
        // read-locked for the rest of this start, even with the right PIN
        got.fill(0);
        let mut ask = |_: Ask| typed(b"482915");
        assert_eq!(unseal(&mut t, &nonce, &mut ask, &mut got), State::Failed);
        assert_eq!(got, [0; PAYLOAD_LEN]);
    }
    // next start: a wrong PIN, then the right one
    {
        let sw = Swtpm::start(&dir, port).expect("swtpm");
        let mut t = sw.tpm();
        let mut seen = Vec::new();
        let mut ask = |a: Ask| {
            seen.push(a);
            if seen.len() == 1 {
                typed(b"000000")
            } else {
                typed(b"482915")
            }
        };
        assert_eq!(unseal(&mut t, &nonce, &mut ask, &mut got), State::Key);
        assert_eq!(seen, vec![Ask::First, Ask::Again { left: 2 }]);
        assert_eq!(&got[8..], &key);
    }
    // three wrong PINs: no key
    {
        let sw = Swtpm::start(&dir, port).expect("swtpm");
        let mut t = sw.tpm();
        got.fill(0);
        let mut ask = |_: Ask| typed(b"111111");
        let s = unseal(&mut t, &nonce, &mut ask, &mut got);
        assert!(s == State::WrongPin || s == State::Locked, "{s:?}");
        assert_eq!(got, [0; PAYLOAD_LEN]);
    }
    // another program ran before the loader (PCR 4 differs): no PIN is asked, no key
    {
        let sw = Swtpm::start(&dir, port).expect("swtpm");
        let mut t = sw.tpm();
        extend(&mut t, 4);
        let mut no = |_: Ask| -> Pin { panic!("no PIN expected after a foreign start") };
        assert_eq!(unseal(&mut t, &nonce, &mut no, &mut got), State::Changed);
        // even a direct read with the right PIN is refused by the TPM (policy)
        let mut out = [0u8; BUF];
        let r = with_session(&mut t, &nonce, &mut out, &|s| read(s, b"482915"));
        // (the lockout of the wrong PINs above may answer first)
        assert!(
            matches!(r.map_err(refusal), Err(Refusal::Policy | Refusal::Locked)),
            "{r:?}"
        );
    }
    // the same index read with a plain password session (as `tpm2_nvread -P <pin>` would): refused
    {
        let sw = Swtpm::start(&dir, port).expect("swtpm");
        let mut t = sw.tpm();
        let mut c = Cmd::new(ST_SESSIONS, CC_NV_READ);
        c.u32(NV_INDEX)
            .u32(NV_INDEX)
            .auth(RS_PW, b"482915")
            .u16(PAYLOAD_LEN as u16)
            .u16(0);
        let mut out = [0u8; BUF];
        let r = send(&mut t, c.done(), &mut out);
        assert!(r.is_err(), "password read must fail");
        // owner authorization does not read it either
        let mut c = Cmd::new(ST_SESSIONS, CC_NV_READ);
        c.u32(RH_OWNER)
            .u32(NV_INDEX)
            .auth(RS_PW, &[])
            .u16(PAYLOAD_LEN as u16)
            .u16(0);
        assert!(
            send(&mut t, c.done(), &mut out).is_err(),
            "owner read must fail"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
