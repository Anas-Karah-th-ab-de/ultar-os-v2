//! # ultar-fuzz – what the fuzz targets run (PRE-PRODUCTION-REMEDIATION-PLAN 6.1, SECURITY-AUDIT K-10)
//!
//! One module per target (`fuzz_targets/<name>.rs` calls its `run`): the real parser code of the
//! system, given bytes the fuzzer chose, the way the system calls it. A panic, an arithmetic
//! overflow (built with `-a`: overflow checks on), a run longer than the time limit or an
//! allocation above the memory limit is a finding.
//!
//! | Target | Code under test | Where the bytes come from |
//! |---|---|---|
//! | `ext4` | `kernel/ultar-kern/src/ext4.rs` (reader and writer, via `ultar-fuzz-kern`) | Ubuntu partition, sticks, LVM volumes |
//! | `exfat` | `drivers/kernel/exfat` | sticks, cards |
//! | `ntfs` | `drivers/kernel/ntfs` (with the vendored `ntfs` crate) | Windows partitions |
//! | `lvm` | `drivers/kernel/lvm` | LVM2 physical volumes |
//! | `loader` | `kernel/ultar-loader` (GPT, slot table, start image), `ultar-slots` | the start disk |
//! | `verity` | `ultar-verity` (area, signature envelope, hash tree, start-image trailer, PE) | system partition, start images |
//! | `pkg` | `ultar-pkg` (outer archive and signature, payload, revocation list) | app packages from the store or a stick |
//! | `netproto` | `ultar-netproto` (DHCP, EAPOL 4-way and group handshake, RSN, SAE, IEs) | the network |
//! | `bus` | `ultar-bus` (reader framing, envelope, the broker's routing step and policy, feature `fuzzing`) | every app: the system bus |
//! | `usb` | `ultar-usbtreiber` (descriptors, HID, streams), `ultar-uac`, the kernel's `gen_xhci/hid.rs` (via `ultar-fuzz-kern`) | USB devices |
//! | `netlink` | the kernel's `rtnl.rs` and `genl.rs` (route requests, nlctrl, nl80211) with WLAN events, via `ultar-fuzz-kern` | every process with a netlink socket; the air (EAPOL, authentication frames) |
//! | `tcp` | `drivers/kernel/tcp` (options, loss recovery with SACK, reports, clocks), whole transfers over a bad way | the network: every segment of a connection |
//! | `rar` | `rarchive` (RAR 1.5–7: headers, LZ, PPMd, filters, AES), as `ultar-unrar` runs it for Files | archives from downloads, sticks, mail |
//! | `codes` | `platform/ultar-codes` (QR codes through `rqrr`, bar codes) | what the camera sees |
//! | `subpictures` | `platform/ultar-subpictures` (subtitles of a Blu-ray and a DVD) | films and the files beside them |
//! | `office` | `apps/ultar-office` (docx, xlsx: read, formulas, written again) | documents from mail, downloads, sticks |
//! | `pdf` | `apps/ultar-office` (`pdf`, `pdfedit`: read, changed, blacked out; with `hayro`) | the same, and scans |
//! | `ics` | `system/core/ultar-ical` (calendar files, series, zones) | invitations |
//! | `archives` | `apps/ultar-files/src/fs` (ZIP, 7z, tar and its packed forms, via `ultar-fuzz-files`) | archives from downloads, sticks, mail |
//!
//! Disk targets read an [`image`]: a few patches over a built-in valid volume or over zeros, so
//! the fuzzer changes structures deep inside a volume with inputs of a few bytes. The seeds
//! ([`seed`]) are made by the same code (and the crates' own builders and signers) when
//! `ULTAR_FUZZ_SEEDS` names a directory; `tools/fuzz/run.sh` does that before every run.

pub mod archives;
pub mod bus;
pub mod codes;
pub mod exfat;
pub mod ext4;
pub mod ics;
pub mod image;
pub mod loader;
pub mod lvm;
pub mod netlink;
pub mod netproto;
pub mod ntfs;
pub mod office;
pub mod pdf;
pub mod pkg;
pub mod rar;
pub mod seed;
pub mod subpictures;
pub mod tcp;
pub mod usb;
pub mod verity;

/// A fixed Ed25519 secret of the fuzzer (never a real key): signs seeds, trusted by the targets.
pub const TEST_SECRET: [u8; 32] = [0x42; 32];

#[cfg(test)]
mod regressions {
    /// A target's name (its folder of inputs) and its entry.
    type Target = (&'static str, fn(&[u8]));

    /// Every input in `tools/fuzz/regressions/<target>/` was a finding, fixed since: it runs
    /// through its target without a panic (`run.sh` replays them as well, with the memory limit).
    #[test]
    fn the_inputs_of_fixed_findings_run_clean() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("regressions");
        let targets: [Target; 19] = [
            ("ext4", crate::ext4::run),
            ("exfat", crate::exfat::run),
            ("ntfs", crate::ntfs::run),
            ("lvm", crate::lvm::run),
            ("loader", crate::loader::run),
            ("verity", crate::verity::run),
            ("pkg", crate::pkg::run),
            ("netproto", crate::netproto::run),
            ("rar", crate::rar::run),
            ("codes", crate::codes::run),
            ("subpictures", crate::subpictures::run),
            ("bus", crate::bus::run),
            ("usb", crate::usb::run),
            ("netlink", crate::netlink::run),
            ("tcp", crate::tcp::run),
            ("office", crate::office::run),
            ("pdf", crate::pdf::run),
            ("ics", crate::ics::run),
            ("archives", crate::archives::run),
        ];
        let mut seen = 0;
        for (name, run) in targets {
            let Ok(files) = std::fs::read_dir(dir.join(name)) else {
                continue;
            };
            for file in files.flatten() {
                run(&std::fs::read(file.path()).unwrap());
                seen += 1;
            }
        }
        assert!(seen > 0, "no regression inputs found in {}", dir.display());
    }
}
