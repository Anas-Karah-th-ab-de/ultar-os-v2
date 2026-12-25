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
pub(crate) struct Swtpm {
    child: Child,
    port: u16,
}

impl Swtpm {
    pub(crate) fn start(dir: &std::path::Path, port: u16) -> Option<Swtpm> {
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
    pub(crate) fn tpm(&self) -> Tcp {
        Tcp(TcpStream::connect(("127.0.0.1", self.port)).unwrap())
    }
}

impl Drop for Swtpm {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(crate) struct Tcp(TcpStream);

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

const KEY: [u8; 64] = {
    let mut k = [0u8; 64];
    let mut i = 0;
    while i < 64 {
        k[i] = i as u8;
        i += 1;
    }
    k
};
const NONCE: [u8; 16] = [7u8; 16];

/// First start: nothing sealed yet; enrol, then read with the PIN; read-locked afterwards.
fn first_start(sw: &Swtpm) {
    let mut t = sw.tpm();
    let mut got = [0u8; PAYLOAD_LEN];
    let mut no = |_: Ask| -> Pin { panic!("no PIN expected") };
    assert_eq!(unseal(&mut t, &NONCE, &mut no, &mut got), State::None);
    let e = Enrol::new(b"482915", 16 << 20, &KEY).unwrap();
    enrol(&mut t, &e, &NONCE).unwrap();
    let mut asked = 0;
    let mut ask = |_: Ask| {
        asked += 1;
        typed(b"482915")
    };
    assert_eq!(unseal(&mut t, &NONCE, &mut ask, &mut got), State::Key);
    assert_eq!(asked, 1);
    assert_eq!(&got[..8], &(16u64 << 20).to_le_bytes());
    assert_eq!(&got[8..], &KEY);
    // read-locked for the rest of this start, even with the right PIN
    got.fill(0);
    let mut ask = |_: Ask| typed(b"482915");
    assert_eq!(unseal(&mut t, &NONCE, &mut ask, &mut got), State::Failed);
    assert_eq!(got, [0; PAYLOAD_LEN]);
}

/// Next start: a wrong PIN, then the right one.
fn wrong_then_right(sw: &Swtpm) {
    let mut t = sw.tpm();
    let mut got = [0u8; PAYLOAD_LEN];
    let mut seen = Vec::new();
    let mut ask = |a: Ask| {
        seen.push(a);
        if seen.len() == 1 {
            typed(b"000000")
        } else {
            typed(b"482915")
        }
    };
    assert_eq!(unseal(&mut t, &NONCE, &mut ask, &mut got), State::Key);
    assert_eq!(seen, vec![Ask::First, Ask::Again { left: 2 }]);
    assert_eq!(&got[8..], &KEY);
}

/// Three wrong PINs: no key.
fn three_wrong(sw: &Swtpm) {
    let mut t = sw.tpm();
    let mut got = [0u8; PAYLOAD_LEN];
    let mut ask = |_: Ask| typed(b"111111");
    let s = unseal(&mut t, &NONCE, &mut ask, &mut got);
    assert!(s == State::WrongPin || s == State::Locked, "{s:?}");
    assert_eq!(got, [0; PAYLOAD_LEN]);
}

/// Another program ran before the loader (PCR 4 differs): no PIN is asked, no key.
fn foreign_start(sw: &Swtpm) {
    let mut t = sw.tpm();
    let mut got = [0u8; PAYLOAD_LEN];
    extend(&mut t, 4);
    let mut no = |_: Ask| -> Pin { panic!("no PIN expected after a foreign start") };
    assert_eq!(unseal(&mut t, &NONCE, &mut no, &mut got), State::Changed);
    // even a direct read with the right PIN is refused by the TPM (policy)
    let mut out = [0u8; BUF];
    let r = with_session(&mut t, &NONCE, &mut out, &|s| read(s, b"482915"));
    // (the lockout of the wrong PINs above may answer first)
    assert!(
        matches!(r.map_err(refusal), Err(Refusal::Policy | Refusal::Locked)),
        "{r:?}"
    );
}

/// The index read with a plain password session (as `tpm2_nvread -P <pin>` would) or with owner
/// authorization: refused.
fn plain_reads(sw: &Swtpm) {
    let mut t = sw.tpm();
    let mut out = [0u8; BUF];
    for (auth, pw, what) in [
        (NV_INDEX, &b"482915"[..], "password"),
        (RH_OWNER, &[][..], "owner"),
    ] {
        let mut c = Cmd::new(ST_SESSIONS, CC_NV_READ);
        c.u32(auth)
            .u32(NV_INDEX)
            .auth(RS_PW, pw)
            .u16(PAYLOAD_LEN as u16)
            .u16(0);
        assert!(
            send(&mut t, c.done(), &mut out).is_err(),
            "{what} read must fail"
        );
    }
}

/// The whole flow against a real TPM 2.0 (swtpm); skipped where swtpm is not installed. Every
/// step is one start of the machine (a fresh swtpm process on the same state).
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
    let steps: [fn(&Swtpm); 5] = [
        first_start,
        wrong_then_right,
        three_wrong,
        foreign_start,
        plain_reads,
    ];
    for step in steps {
        step(&Swtpm::start(&dir, port).expect("swtpm"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_laboratory_start_answers_only_the_first_question_with_the_laboratory_pin() {
    match lab_answer(Ask::First, true) {
        Some(Pin::Typed(d, n)) => assert_eq!(&d[..n], LAB_PIN),
        _ => panic!("the laboratory PIN"),
    }
    // a wrong laboratory PIN: the installation chose its own, the person answers
    assert!(lab_answer(Ask::Again { left: 2 }, true).is_none());
    // without the marker or in a release loader: always the person
    assert!(lab_answer(Ask::First, false).is_none());
}
