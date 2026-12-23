//! Target `verity`: the verified start of `ultar-verity` as the kernel (`kernel/ultar-kern/src/verity.rs`)
//! and the loader use it.
//!
//! * no flag: a system partition – ext4 superblock → where the header lies, the header, the
//!   signature envelope, `verity.conf`, the start decision, then every data block through the hash
//!   tree (read from the image as the kernel's mapping reads it);
//! * flag [`CONF`]: the input after the flags is a `verity.conf` that a trusted key signed (the
//!   fuzzer signs it): what the kernel does with any signed configuration on the base partition;
//! * flag [`START_IMAGE`]: the input after the flags is a start image with its trailer (PE length,
//!   trailer form, certificate, signature), and the parsers of the floor files and envelopes.

use crate::image::{self, read_at};
use std::sync::OnceLock;
use ultar_verity::area::{self, HEADER};
use ultar_verity::conf::{self, Conf};
use ultar_verity::kerncert::{Cert, CERT_LEN};
use ultar_verity::kernsig::{self, Role};
use ultar_verity::policy::{self, Decision, Facts};
use ultar_verity::tree::{self, Geometry, Verifier, BLOCK};
use ultar_verity::{floor, pe, sign};

/// Largest partition.
pub const MAX: usize = 1 << 20;
/// Flag: a signed `verity.conf`.
pub const CONF: u8 = 2;
/// Flag: a start image.
pub const START_IMAGE: u8 = 4;

const DATA_BLOCKS: u64 = 4;
const SALT: [u8; 4] = [1, 2, 3, 4];

/// The base partition and its configuration.
struct Base {
    image: Vec<u8>,
    conf: Conf,
}

/// An ext4 superblock for `blocks` blocks of 4 KiB at 1024, data, header, tree.
fn build() -> Base {
    let data_bytes = DATA_BLOCKS as usize * BLOCK;
    let hash_offset = data_bytes + HEADER as usize;
    let geo = Geometry::new(DATA_BLOCKS);
    let mut image = vec![0u8; hash_offset + geo.map_or(0, |g| g.tree_bytes() as usize)];
    let sb = &mut image[1024..2048];
    sb[0x04..0x08].copy_from_slice(&(DATA_BLOCKS as u32).to_le_bytes());
    sb[0x18..0x1C].copy_from_slice(&2u32.to_le_bytes());
    sb[0x38..0x3A].copy_from_slice(&0xEF53u16.to_le_bytes());
    for (i, b) in image[2048..data_bytes].iter_mut().enumerate() {
        *b = (i % 251) as u8;
    }
    let data = image[..data_bytes].to_vec();
    let fill = |b: u64, buf: &mut [u8]| {
        buf.copy_from_slice(&data[b as usize * BLOCK..][..BLOCK]);
        Ok::<(), ()>(())
    };
    let (tree_bytes, root) = geo
        .and_then(|g| tree::build(&g, &SALT, fill).ok())
        .unwrap_or_default();
    image[hash_offset..].copy_from_slice(&tree_bytes);
    let conf = Conf {
        root,
        salt: SALT.to_vec(),
        data_blocks: DATA_BLOCKS,
        hash_offset: hash_offset as u64,
        rollback_index: 3,
    };
    let header = header(conf::render(&conf).as_bytes()).unwrap_or_default();
    image[data_bytes..hash_offset].copy_from_slice(&header);
    Base { image, conf }
}

fn base() -> &'static Base {
    static BASE: OnceLock<Base> = OnceLock::new();
    BASE.get_or_init(build)
}

/// The header for `conf`, signed with the fuzzer's key.
fn header(conf: &[u8]) -> Option<Vec<u8>> {
    area::encode(conf, Some(&sign::seal(conf, &crate::TEST_SECRET)?))
}

/// The seeds: the partition unchanged and from zeros, its configuration, a signed start image.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut conf = vec![CONF];
    conf.extend_from_slice(conf::render(&base().conf).as_bytes());
    let mut start = vec![START_IMAGE];
    start.extend_from_slice(&crate::loader::kernel_image(7));
    vec![
        image::unchanged(0),
        image::encode(0, &base().image),
        conf,
        start,
    ]
}

fn keys() -> [[u8; 32]; 1] {
    [sign::public_of(&crate::TEST_SECRET)]
}

/// The kernel's start decision for `image`, with `header` instead of the image's own when given.
fn decide(image: &[u8], header: Option<&[u8]>) -> Decision {
    let part_bytes = image.len() as u64;
    let data_bytes = image.get(1024..2048).and_then(area::data_bytes);
    if let Some(d) = data_bytes {
        assert!(
            d.checked_add(HEADER).is_some(),
            "the header behind the file system lies beyond 2^64"
        );
    }
    let mut region = vec![0u8; HEADER as usize];
    match header {
        Some(h) => {
            let n = h.len().min(region.len());
            region[..n].copy_from_slice(&h[..n]);
        }
        None => {
            let inside =
                data_bytes.filter(|d| d.checked_add(HEADER).is_some_and(|end| end <= part_bytes));
            if let Some(d) = inside {
                read_at(image, d, &mut region);
            }
        }
    }
    let keys = keys();
    let facts = Facts {
        lab: false,
        data_bytes,
        part_bytes,
        header: area::parse(&region),
        record_root: Some(base().conf.root).filter(|_| header.is_none()),
        floor: Ok(0),
        keys: &keys,
        roots: &keys,
    };
    policy::decide(&facts)
}

/// Every data block through the verifier, as the kernel's verity device reads them.
fn read_all(image: &[u8], c: &Conf) {
    let Some(geo) = Geometry::new(c.data_blocks) else {
        return;
    };
    let mut v = Verifier::new(geo, &c.salt, c.root, 4);
    let mut data = vec![0u8; BLOCK];
    for b in 0..c.data_blocks.min(64) {
        let ok = read_at(image, b * BLOCK as u64, &mut data);
        let mut read_hash = |pos: u64, out: &mut [u8]| {
            pos.checked_mul(BLOCK as u64)
                .and_then(|o| o.checked_add(c.hash_offset))
                .is_some_and(|o| read_at(image, o, out))
        };
        if ok {
            let _ = v.verify(b, &data, &mut read_hash);
        }
    }
    let _ = v.stats();
}

fn start_image(region: &[u8]) {
    let roots = keys();
    let _ = kernsig::check(region, Role::Kernel, &roots);
    let _ = kernsig::check(region, Role::Rescue, &roots);
    let head = &region[..region.len().min(pe::HEADER_READ)];
    let _ = pe::image_len(head, pe::MACHINE);
    let _ = pe::cert_table(head, pe::MACHINE);
    if let Some(c) = region
        .get(..CERT_LEN)
        .and_then(|c| <&[u8; CERT_LEN]>::try_from(c).ok())
    {
        if let Ok(cert) = Cert::parse(c) {
            let _ = cert.allows(Role::Kernel, 1);
        }
    }
    let _ = floor::decode(region);
    let _ = sign::body(region);
    let _ = sign::verify(region, region, &roots);
    let _ = sign::verify_any(region, region, &roots, &roots);
}

/// See the module documentation.
pub fn run(data: &[u8]) {
    let flags = data.first().copied().unwrap_or(0);
    let rest = data.get(1..).unwrap_or_default();
    if flags & START_IMAGE != 0 {
        start_image(rest);
        return;
    }
    if flags & CONF != 0 {
        let _ = conf::parse(rest);
        let Some(h) = header(rest) else { return };
        if let Decision::Verified(c) = decide(&base().image, Some(&h)) {
            read_all(&base().image, &c);
        }
        return;
    }
    let image = image::decode(data, &base().image, MAX).bytes;
    if let Decision::Verified(c) = decide(&image, None) {
        read_all(&image, &c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_base_partition_is_verified_and_its_blocks_pass() {
        let b = base();
        let Decision::Verified(c) = decide(&b.image, None) else {
            panic!("not verified")
        };
        let geo = Geometry::new(c.data_blocks).unwrap();
        let mut v = Verifier::new(geo, &c.salt, c.root, 4);
        let mut read_hash =
            |pos: u64, out: &mut [u8]| read_at(&b.image, c.hash_offset + pos * 4096, out);
        for blk in 0..c.data_blocks {
            let data = &b.image[blk as usize * BLOCK..][..BLOCK];
            v.verify(blk, data, &mut read_hash).unwrap();
        }
        let image = crate::loader::kernel_image(7);
        assert!(kernsig::check(&image, Role::Kernel, &keys()).is_ok());
        for s in seeds() {
            run(&s);
        }
    }
}
