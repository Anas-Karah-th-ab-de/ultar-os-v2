use super::*;
use crate::seal::tests::Swtpm;
use std::process::Command;

/// A TPM that stops answering after `left` commands: the power went off there.
struct Cut<'a> {
    tpm: &'a mut dyn Tpm,
    left: usize,
}

impl Tpm for Cut<'_> {
    fn submit(&mut self, cmd: &[u8], out: &mut [u8; BUF]) -> Option<usize> {
        self.left = self.left.checked_sub(1)?;
        self.tpm.submit(cmd, out)
    }
}

/// `TPM2_Clear` under the lockout authorization, as the firmware's "clear TPM" does.
fn clear(tpm: &mut dyn Tpm) {
    let mut c = Cmd::new(ST_SESSIONS, 0x126);
    c.u32(0x4000_000A).auth(RS_PW, &[]);
    run(tpm, c.done(), &mut [0; BUF]).unwrap();
}

/// The index with other attributes, as another system might have left it there.
fn foreign(tpm: &mut dyn Tpm) {
    let mut c = Cmd::new(ST_SESSIONS, CC_NV_DEFINE_SPACE);
    c.u32(RH_OWNER).auth(RS_PW, &[]).b2(&[]);
    c.u16(14).u32(INDEX).u16(ALG_SHA256);
    c.u32((1 << 2) | (1 << 18)).b2(&[]).u16(LEN as u16);
    run(tpm, c.done(), &mut [0; BUF]).unwrap();
}

fn state(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-idkey-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Against a real TPM 2.0 (swtpm); every start of the machine is a new process on the same state.
#[test]
fn one_key_per_tpm_from_the_first_start_on() {
    if Command::new("swtpm").arg("--version").output().is_err() {
        eprintln!("swtpm missing – one_key_per_tpm_from_the_first_start_on skipped");
        return;
    }
    let port = 27000 + (std::process::id() % 1000) as u16 * 2;
    let (one, two) = (state("one"), state("two"));
    let start = |dir: &std::path::Path| Swtpm::start(dir, port).expect("swtpm");
    // cut after each command of the first start: the next one makes it good, and it stays
    for left in 0..6 {
        let sw = start(&one);
        let mut tpm = sw.tpm();
        clear(&mut tpm);
        let first = obtain(&mut Cut {
            tpm: &mut tpm,
            left,
        });
        assert!(first.is_err(), "cut after {left}: {first:?}");
        drop(sw);
        let key = obtain(&mut start(&one).tpm()).unwrap();
        assert_ne!(key, [0; LEN]);
        assert_eq!(obtain(&mut start(&one).tpm()), Ok(key), "after {left}");
    }
    let sw = start(&one);
    let mut tpm = sw.tpm();
    let key = obtain(&mut tpm).unwrap();
    // locked for good: nobody replaces it
    let mut write = on_index(CC_NV_WRITE);
    write.b2(&[7; LEN]).u16(0);
    assert!(run(&mut tpm, write.done(), &mut [0; BUF]).is_err());
    assert_eq!(obtain(&mut tpm), Ok(key));
    drop(sw);
    // another TPM has another one, a cleared TPM too
    let sw = start(&two);
    let mut tpm = sw.tpm();
    let other = obtain(&mut tpm).unwrap();
    assert_ne!(other, key);
    clear(&mut tpm);
    assert_ne!(obtain(&mut tpm).unwrap(), other);
    // a foreign index is left alone
    clear(&mut tpm);
    foreign(&mut tpm);
    assert_eq!(obtain(&mut tpm), Err(Fail::Foreign));
    drop(sw);
    let _ = std::fs::remove_dir_all(&one);
    let _ = std::fs::remove_dir_all(&two);
}

#[test]
fn a_tpm_that_does_not_answer_gives_nothing() {
    struct Silent;
    impl Tpm for Silent {
        fn submit(&mut self, _: &[u8], _: &mut [u8; BUF]) -> Option<usize> {
            None
        }
    }
    assert_eq!(obtain(&mut Silent), Err(Fail::Rc(0)));
}

#[test]
fn the_attributes_as_the_tools_print_them() {
    assert_eq!(ATTRS, 0x0204_2004);
    assert!(define().bytes().len() < BUF);
}
