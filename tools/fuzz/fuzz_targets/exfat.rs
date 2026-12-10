#![no_main]
//! Fuzz target `exfat`: see `ultar_fuzz::exfat`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("exfat", ultar_fuzz::exfat::seeds), |data: &[u8]| {
    ultar_fuzz::exfat::run(data)
});
