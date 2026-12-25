//! "Pack…" (OFFEN-PLAN 9.8b): files that are packed already go into an archive as they are, and the
//! lock of a 7z is as strong as 7-Zip's own.
mod common;

use common::packing::{filled, noise, packed, run, same, WORD};
use common::*;
use ultar_files::fs::archive::{extract_with, How, PackFormat};
use ultar_files::fs::AreaId;

/// How each file of a zip is held: by its name whether it is there as it was.
fn stored(zip: &std::path::Path) -> Vec<(String, bool)> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
    let held = (0..zip.len()).map(|i| {
        let file = zip.by_index_raw(i).unwrap();
        let name = file.name().unwrap().into_owned();
        (name, file.compression() == zip::CompressionMethod::Stored)
    });
    held.collect()
}

/// Films, photos and archives go in as they are: trying to pack them took 7z half an hour for
/// 3 GB and saved nothing. A disk image that only begins like one is packed.
#[test]
fn what_is_packed_already_goes_in_as_it_is() {
    let film = noise(3_000_000);
    let mut disk = noise(1_000_000);
    disk.resize(4_000_000, 0);
    for (format, word) in [
        (PackFormat::Zip, None),
        (PackFormat::Zip, Some(WORD)),
        (PackFormat::SevenZ, None),
        (PackFormat::SevenZ, Some(WORD)),
        (PackFormat::TarZst, None),
    ] {
        let root = filled();
        root.write("documents/Reise/film.raw", &film);
        root.write("documents/Reise/disk.img", &disk);
        let how = How {
            format,
            password: word.map(str::to_owned),
            part: None,
        };
        let name = format!("dicht{}", format.ending());
        let from = std::time::Instant::now();
        let report = packed(&root, &name, &how);
        assert_eq!(report.done.len(), 1, "{how:?} {report:?}");
        println!("{how:?}: {:?}", from.elapsed());
        let made = root.path(&format!("documents/{name}"));
        let bytes = std::fs::read(&made).unwrap();
        let has = |what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        // the film as it was, unless it is locked; the image shrank to its first part
        assert_eq!(has(&film[1_500_000..1_500_064]), word.is_none(), "{how:?}");
        assert!(
            (4_700_000..5_200_000).contains(&bytes.len()),
            "{how:?}: {}",
            bytes.len()
        );
        if format == PackFormat::Zip {
            let mut held = stored(&made);
            held.retain(|(_, as_it_was)| *as_it_was);
            held.retain(|(name, _)| !name.ends_with('/'));
            assert_eq!(held, [("Reise/film.raw".to_owned(), true)], "{how:?}");
        }
        if let Some(out) = std::env::var_os("ULTAR_PACK_OUT") {
            let to = format!("dicht-{}{}", word.is_some(), format.ending());
            std::fs::copy(&made, std::path::Path::new(&out).join(to)).unwrap();
        }
        let archive = loc(AreaId::Documents, &[&name]);
        let report = run(&root, |job, fs| extract_with(job, fs, &archive, word));
        assert!(report.failed.is_empty(), "{how:?} {report:?}");
        same(&root, &format!("{how:?}"), "dicht");
        for (file, whole) in [("film.raw", &film), ("disk.img", &disk)] {
            let back = root.path(&format!("documents/dicht/Reise/{file}"));
            assert!(std::fs::read(back).unwrap() == *whole, "{how:?}: {file}");
        }
    }
}

/// The key of a locked 7z takes as much work as 7-Zip's own (2^19 rounds; the crate alone: 2^8),
/// and no two files are locked from the same start.
#[test]
fn a_locked_7z_is_as_hard_to_guess_as_one_of_7_zip() {
    let root = filled();
    let how = How {
        format: PackFormat::SevenZ,
        password: Some(WORD.into()),
        part: None,
    };
    assert_eq!(packed(&root, "fest.7z", &how).done.len(), 1);
    let file = std::fs::File::open(root.path("documents/fest.7z")).unwrap();
    let mut file = std::io::BufReader::new(file);
    let archive = sevenz_rust2::Archive::read(&mut file, &WORD.into()).unwrap();
    let coders = archive.blocks.iter().flat_map(|b| &b.coders);
    let aes = sevenz_rust2::EncoderMethod::ID_AES256_SHA256;
    let locks: Vec<&[u8]> = coders
        .filter(|c| c.encoder_method_id() == aes)
        .map(|c| c.properties())
        .collect();
    assert_eq!(locks.len(), 3, "a.txt, Bild.raw and c.txt");
    let mut starts: Vec<&[u8]> = locks.iter().map(|p| &p[18..34]).collect();
    starts.sort_unstable();
    starts.dedup();
    assert_eq!(starts.len(), locks.len(), "each its own start");
    for lock in locks {
        assert_eq!(lock[0] & 63, 19, "2^19 rounds");
    }
}
