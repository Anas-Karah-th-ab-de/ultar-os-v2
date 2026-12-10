#![no_main]
//! Fuzz target `ntfs`: see `ultar_fuzz::ntfs`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("ntfs", ultar_fuzz::ntfs::seeds), |data: &[u8]| {
    ultar_fuzz::ntfs::run(data)
});
