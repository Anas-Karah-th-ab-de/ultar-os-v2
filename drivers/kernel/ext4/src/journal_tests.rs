use super::journal::{keep_crc, replay, Block, Refused, Super};
use std::collections::BTreeMap;

fn crc(mut c: u32, data: &[u8]) -> u32 {
    for b in data {
        c ^= u32::from(*b);
        for _ in 0..8 {
            c = if c & 1 != 0 { c >> 1 ^ 0x82F6_3B78 } else { c >> 1 };
        }
    }
    c
}

const BS: usize = 1024;

fn sup(incompat: u32) -> Super {
    Super {
        block_size: BS as u32,
        maxlen: 40,
        first: 1,
        sequence: 7,
        start: 30,
        incompat,
        uuid: *b"0123456789abcdef",
    }
}

fn block(n: u8) -> Vec<u8> {
    (0..BS).map(|i| n ^ (i % 97) as u8).collect()
}

/// Puts transaction `sequence` at journal block `at` (round the end); the block after it.
fn write(
    s: &Super,
    log: &mut [Vec<u8>],
    at: u32,
    sequence: u32,
    blocks: &[(u64, &[u8])],
    commit: bool,
) -> u32 {
    let f = s.format(crc);
    let mut all = f.body(sequence, blocks);
    if commit {
        all.extend(f.commit(sequence, 1_765_000_000));
    }
    let n = (all.len() / BS) as u32;
    assert_eq!(n + u32::from(!commit), f.blocks_for(blocks.len()));
    for (k, b) in all.chunks(BS).enumerate() {
        log[s.after(at, k as u32) as usize] = b.to_vec();
    }
    s.after(at, n)
}

/// The answer of the replay and the blocks it wrote.
type Replayed = (Result<(u32, u64), Refused>, BTreeMap<u64, Vec<u8>>);

fn run(s: &Super, log: &[Vec<u8>]) -> Replayed {
    run_with(s, log, &[], None)
}

/// The same with torn blocks, and one the disk refuses.
fn run_with(s: &Super, log: &[Vec<u8>], torn: &[u32], failed: Option<u32>) -> Replayed {
    let mut home = BTreeMap::new();
    let mut read = |b: u32| match log.get(b as usize) {
        _ if torn.contains(&b) => Block::Torn,
        Some(data) if failed != Some(b) => Block::Read(data.clone()),
        _ => Block::Failed,
    };
    let r = replay(s, crc, &mut read, &mut |b, d| {
        home.insert(b, d.to_vec());
        Some(())
    });
    (r, home)
}

/// Every layout (checksums v3, v2, none; 32- and 64-bit numbers), round the end of the journal, with
/// a block that starts with the journal's own magic; the last transaction has no commit block.
#[test]
fn committed_transactions_come_back_and_others_do_not() {
    for incompat in [0, 2, 8, 8 | 2, 0x10, 0x10 | 2] {
        let s = sup(incompat);
        let far = if incompat & 2 != 0 || incompat & 0x10 != 0 { 5 << 32 | 9 } else { 9 };
        let mut log = vec![vec![0u8; BS]; 40];
        let mut magic = block(3);
        magic[..4].copy_from_slice(&0xC03B_3998u32.to_be_bytes());
        let at = write(&s, &mut log, s.start, 7, &[(3, &block(1)), (far, &magic)], true);
        let second = [2, 4, 5, 6].map(block);
        let list: Vec<(u64, &[u8])> = (3..).zip(second.iter().map(Vec::as_slice)).collect();
        let at = write(&s, &mut log, at, 8, &list, true);
        write(&s, &mut log, at, 9, &[(3, &block(9))], false);
        let (r, home) = run(&s, &log);
        // block 3 came twice and is written once
        assert_eq!(r, Ok((9, 5)), "{incompat:#x}");
        let mut want: BTreeMap<u64, Vec<u8>> = (3..).zip(second).collect();
        want.insert(far, magic);
        assert!(home == want, "{incompat:#x}");
    }
}

/// More blocks than one descriptor block names.
#[test]
fn a_transaction_with_several_descriptor_blocks_comes_back() {
    let s = Super { maxlen: 400, ..sup(0x12) };
    let mut log = vec![vec![0u8; BS]; 400];
    let all: Vec<Vec<u8>> = (0..200u8).map(block).collect();
    let list: Vec<(u64, &[u8])> = (1000..).zip(all.iter().map(Vec::as_slice)).collect();
    write(&s, &mut log, 30, 7, &list, true);
    let (r, home) = run(&s, &log);
    assert_eq!(r, Ok((8, 200)));
    assert!(all.iter().enumerate().all(|(i, b)| home[&(1000 + i as u64)] == *b));
}

/// A block of a committed transaction that does not match its checksum: nothing is written at all.
#[test]
fn a_damaged_journal_writes_nothing() {
    let s = sup(0x10);
    let mut log = vec![vec![0u8; BS]; 40];
    write(&s, &mut log, 30, 7, &[(3, &block(1)), (4, &block(2))], true);
    log[32][100] ^= 1;
    let (r, home) = run(&s, &log);
    assert_eq!(r, Err(Refused::Damaged));
    assert!(home.is_empty());
}

/// A revoke record (Linux writes them) keeps older copies of a block away, not newer ones.
/// Where the power went while the last transaction was written, any of its blocks may be torn, and its
/// commit block: the journal ends before it. In one that has its commit block a torn block is damage,
/// also when it is the descriptor and nothing says any more how long it is; and a disk that refuses is
/// no end.
#[test]
fn a_torn_end_is_the_end_and_a_torn_middle_is_damage() {
    for incompat in [0, 2, 0x10, 0x10 | 2] {
        let s = sup(incompat);
        let mut log = vec![vec![0u8; BS]; 40];
        let first = [(3, block(1)), (4, block(2))];
        let first = first.each_ref().map(|(b, d)| (*b, d.as_slice()));
        let at = write(&s, &mut log, s.start, 7, &first, true);
        let end = write(&s, &mut log, at, 8, &[(3, &block(5)), (6, &block(6))], false);
        let last: Vec<u32> = (0..4).map(|k| s.after(at, k)).collect();
        assert_eq!(last[3], end);
        // nothing of the second transaction counts, whatever of it is torn
        for torn in 0..16u32 {
            let torn: Vec<u32> = (0..4).filter(|k| torn & 1 << k != 0).map(|k| last[k]).collect();
            let (r, home) = run_with(&s, &log, &torn, None);
            assert_eq!(r, Ok((8, 2)), "{incompat}: {torn:?}");
            assert_eq!(home, BTreeMap::from([(3, block(1)), (4, block(2))]));
        }
        // the disk refuses the place of its descriptor, or one that is looked at behind a torn one
        assert_eq!(run_with(&s, &log, &[], Some(last[0])).0, Err(Refused::Device));
        assert_eq!(run_with(&s, &log, &last[..1], Some(last[2])).0, Err(Refused::Device));
        // with its commit block the second one counts: now a torn block of it is damage
        log[end as usize] = s.format(crc).commit(8, 1);
        assert_eq!(run(&s, &log).0, Ok((9, 3)));
        for k in 0..3 {
            let (r, home) = run_with(&s, &log, &last[k..=k], None);
            assert_eq!((r, home.len()), (Err(Refused::Damaged), 0), "{incompat}: block {k}");
        }
        // so is one of the first: the second says that it was whole
        assert_eq!(run_with(&s, &log, &[s.start], None).0, Err(Refused::Damaged));
        assert_eq!(run_with(&s, &log, &[s.after(at, 39 - 1)], None).0, Err(Refused::Damaged));
    }
}

#[test]
fn a_revoked_block_is_not_written_from_older_transactions() {
    let s = sup(1);
    let mut log = vec![vec![0u8; BS]; 40];
    let mut at = write(&s, &mut log, 30, 7, &[(3, &block(1)), (4, &block(2))], true);
    let mut r = vec![0u8; BS];
    for (o, v) in [(0, 0xC03B_3998u32), (4, 5), (8, 8), (12, 24), (16, 3), (20, 4)] {
        r[o..o + 4].copy_from_slice(&v.to_be_bytes());
    }
    log[at as usize] = r;
    at = s.after(at, 1);
    log[at as usize] = s.format(crc).commit(8, 0);
    write(&s, &mut log, s.after(at, 1), 9, &[(4, &block(8))], true);
    let (r, home) = run(&s, &log);
    assert_eq!(r, Ok((10, 1)));
    assert!(home == [(4, block(8))].into());
}

#[test]
fn a_journal_superblock_is_stored_and_read_with_its_checksum() {
    let mut b = vec![0u8; 1024];
    for (o, v) in [(0, 0xC03B_3998u32), (4, 4), (12, 1024), (16, 40), (20, 1)] {
        b[o..o + 4].copy_from_slice(&v.to_be_bytes());
    }
    let mut s = Super::parse(&b, 1024, 40).unwrap();
    s.incompat = Super::features(true, true);
    (s.start, s.sequence) = (5, 99);
    s.store(&mut b, crc);
    let again = Super::parse(&b, 1024, 40).unwrap();
    assert!(again == s && again.checksum_ok(&b, crc));
    b[24] ^= 1;
    assert!(!again.checksum_ok(&b, crc));
    // longer than its inode, another block size, an unknown feature, a start outside
    assert!(Super::parse(&b, 1024, 39).is_none());
    assert!(Super::parse(&b, 4096, 40).is_none());
    for (o, v) in [(43, 0x20), (31, 200)] {
        let mut bad = b.clone();
        bad[o] = v;
        assert!(Super::parse(&bad, 1024, 40).is_none());
    }
}

#[test]
fn four_bytes_keep_a_checksum() {
    let mut b: Vec<u8> = (0..1020u32).map(|i| (i * i) as u8).collect();
    let want = crc(!0, &b);
    b[12] ^= 0x55;
    b[300] = 7;
    assert_ne!(crc(!0, &b), want);
    let four = keep_crc(&b, 0x184, want, crc);
    b[0x184..0x188].copy_from_slice(&four);
    assert_eq!(crc(!0, &b), want);
}
