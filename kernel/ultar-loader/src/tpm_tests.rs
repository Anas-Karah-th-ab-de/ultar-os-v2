//! TPM 2.0 commands of the floor anchor: bytes after TPM 2.0 Library Part 3, answers after Part 2.

use super::*;
use crate::anchor::Index;

/// The password session with an empty password, as every command with sessions carries it.
const AUTH: [u8; 13] = [0, 0, 0, 9, 0x40, 0, 0, 9, 0, 0, 0, 0, 0];

fn header(tag: u16, len: usize, code: u32) -> Vec<u8> {
    let mut v = tag.to_be_bytes().to_vec();
    v.extend((len as u32).to_be_bytes());
    v.extend(code.to_be_bytes());
    v
}

#[test]
fn read_public_is_the_bare_command() {
    let mut want = header(0x8001, 14, 0x169);
    want.extend(0x0180_554Cu32.to_be_bytes());
    assert_eq!(read_public(COUNTER).bytes(), want);
}

#[test]
fn define_space_with_owner_and_empty_password() {
    let c = define(BASE, BASE_ATTRS);
    let mut want = header(0x8002, 45, 0x12A);
    want.extend(RH_OWNER.to_be_bytes());
    want.extend(AUTH);
    want.extend([0, 0]); // auth of the index: empty
    want.extend([0, 14]);
    want.extend(BASE.to_be_bytes());
    want.extend([0, 0x0B]); // SHA-256
    want.extend(BASE_ATTRS.to_be_bytes());
    want.extend([0, 0, 0, 8]); // no policy, 8 bytes
    assert_eq!(c.bytes(), want);
    // the attribute words as tpm2-tools prints them
    assert_eq!(BASE_ATTRS, 0x0206_2004);
    assert_eq!(COUNTER_ATTRS, 0x0206_0014);
}

#[test]
fn index_commands_name_the_index_twice() {
    for (c, code) in [(increment(COUNTER), 0x134u32), (write_lock(BASE), 0x138)] {
        let idx = if code == 0x134 { COUNTER } else { BASE };
        let mut want = header(0x8002, 31, code);
        want.extend(idx.to_be_bytes());
        want.extend(idx.to_be_bytes());
        want.extend(AUTH);
        assert_eq!(c.bytes(), want);
    }
    let mut want = header(0x8002, 31, 0x122);
    want.extend(RH_OWNER.to_be_bytes());
    want.extend(COUNTER.to_be_bytes());
    want.extend(AUTH);
    assert_eq!(undefine(COUNTER).bytes(), want);
}

#[test]
fn read_and_write_carry_size_offset_and_value() {
    let mut want = header(0x8002, 35, 0x14E);
    want.extend(BASE.to_be_bytes());
    want.extend(BASE.to_be_bytes());
    want.extend(AUTH);
    want.extend([0, 8, 0, 0]);
    assert_eq!(read(BASE).bytes(), want);
    let mut want = header(0x8002, 43, 0x137);
    want.extend(BASE.to_be_bytes());
    want.extend(BASE.to_be_bytes());
    want.extend(AUTH);
    want.extend([0, 8, 1, 2, 3, 4, 5, 6, 7, 8, 0, 0]);
    assert_eq!(write(BASE, 0x0102_0304_0506_0708).bytes(), want);
    for c in [define(COUNTER, COUNTER_ATTRS), write(BASE, u64::MAX)] {
        assert!(c.bytes().len() <= MAX_COMMAND);
    }
}

fn answer(tag: u16, rc: u32, body: &[u8]) -> Vec<u8> {
    let mut v = header(tag, 10 + body.len(), rc);
    v.extend(body);
    v
}

fn public(index: u32, attrs: u32, policy: &[u8], size: u16) -> Vec<u8> {
    let mut b = ((14 + policy.len()) as u16).to_be_bytes().to_vec();
    b.extend(index.to_be_bytes());
    b.extend([0, 0x0B]);
    b.extend(attrs.to_be_bytes());
    b.extend((policy.len() as u16).to_be_bytes());
    b.extend(policy);
    b.extend(size.to_be_bytes());
    // TPM2B_NAME: nameAlg + digest
    b.extend([0, 34, 0, 0x0B]);
    b.extend([0xAB; 32]);
    answer(0x8001, 0, &b)
}

#[test]
fn read_public_answers() {
    let a = public(COUNTER, COUNTER_ATTRS | WRITTEN, &[], 8);
    assert_eq!(
        parse_read_public(&a, COUNTER),
        Ok(Public::Defined {
            attrs: COUNTER_ATTRS | WRITTEN,
            size: 8
        })
    );
    // a policy moves dataSize back
    let a = public(BASE, BASE_ATTRS, &[7; 32], 8);
    assert_eq!(
        parse_read_public(&a, BASE),
        Ok(Public::Defined {
            attrs: BASE_ATTRS,
            size: 8
        })
    );
    // the answer is about another index
    assert_eq!(parse_read_public(&a, COUNTER), Err(Fail::Malformed));
    // TPM_RC_HANDLE + TPM_RC_1 (0x18B): not defined
    assert_eq!(
        parse_read_public(&answer(0x8001, 0x18B, &[]), BASE),
        Ok(Public::Missing)
    );
    // any other refusal is an error, never "missing"
    for rc in [0x101, 0x9A2, 0x921, 0x1C4, 0x08B | 0x40] {
        assert_eq!(
            parse_read_public(&answer(0x8001, rc, &[]), BASE),
            Err(Fail::Rc(rc)),
            "{rc:#x}"
        );
    }
    // cut answers
    let a = public(COUNTER, COUNTER_ATTRS, &[], 8);
    for n in [0, 5, 9, 12, 25] {
        assert_eq!(
            parse_read_public(&a[..n], COUNTER),
            Err(Fail::Malformed),
            "{n}"
        );
    }
}

fn nv_read_answer(value: u64) -> Vec<u8> {
    let mut b = 10u32.to_be_bytes().to_vec(); // parameterSize
    b.extend([0, 8]);
    b.extend(value.to_be_bytes());
    b.extend([0, 0, 1, 0, 0]); // session: empty nonce, continueSession, empty hmac
    answer(0x8002, 0, &b)
}

#[test]
fn read_answers() {
    assert_eq!(parse_read(&nv_read_answer(0x1122)), Ok(0x1122));
    assert_eq!(parse_read(&nv_read_answer(u64::MAX)), Ok(u64::MAX));
    // TPM_RC_NV_UNINITIALIZED
    assert_eq!(
        parse_read(&answer(0x8001, 0x14A, &[])),
        Err(Fail::Rc(0x14A))
    );
    let mut short = nv_read_answer(1);
    short[15] = 4;
    assert_eq!(parse_read(&short), Err(Fail::Malformed));
    let a = nv_read_answer(1);
    assert_eq!(parse_read(&a[..20]), Err(Fail::Malformed));
    assert_eq!(ok(&answer(0x8002, 0, &[0, 0, 0, 0, 0, 0, 1, 0, 0])), Ok(()));
    assert_eq!(ok(&answer(0x8002, 0x148, &[])), Err(Fail::Rc(0x148)));
}

#[test]
fn only_exactly_our_attributes_count() {
    let st = |kind, attrs, size| classify(kind, Public::Defined { attrs, size });
    assert_eq!(
        classify(Kind::Base, Public::Missing),
        Seen::State(Index::Missing)
    );
    assert_eq!(
        st(Kind::Counter, COUNTER_ATTRS, 8),
        Seen::State(Index::Unwritten)
    );
    assert_eq!(
        st(Kind::Counter, COUNTER_ATTRS | WRITTEN, 8),
        Seen::ReadValue
    );
    assert_eq!(st(Kind::Base, BASE_ATTRS, 8), Seen::State(Index::Open));
    assert_eq!(
        st(Kind::Base, BASE_ATTRS | WRITTEN, 8),
        Seen::State(Index::Open)
    );
    assert_eq!(
        st(Kind::Base, BASE_ATTRS | WRITTEN | WRITELOCKED, 8),
        Seen::ReadValue
    );
    assert_eq!(
        st(Kind::Base, BASE_ATTRS | WRITELOCKED, 8),
        Seen::State(Index::Foreign)
    );
    // an ordinary index in place of the counter (writable at will), a base that can be rewritten,
    // a password, other sizes
    for (kind, attrs, size) in [
        (Kind::Counter, BASE_ATTRS | WRITTEN, 8),
        (Kind::Counter, COUNTER_ATTRS & !NT_COUNTER | WRITTEN, 8),
        (
            Kind::Base,
            BASE_ATTRS & !WRITEDEFINE | WRITTEN | WRITELOCKED,
            8,
        ),
        (Kind::Base, BASE_ATTRS | (1 << 3) | WRITTEN | WRITELOCKED, 8),
        (Kind::Counter, (COUNTER_ATTRS & !AUTHREAD) | WRITTEN, 8),
        (Kind::Base, BASE_ATTRS | WRITTEN | WRITELOCKED, 4),
        (Kind::Counter, COUNTER_ATTRS | WRITTEN, 16),
    ] {
        assert_eq!(
            st(kind, attrs, size),
            Seen::State(Index::Foreign),
            "{kind:?} {attrs:#x}"
        );
    }
}
