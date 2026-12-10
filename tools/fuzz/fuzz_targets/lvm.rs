#![no_main]
//! Fuzz target `lvm`: see `ultar_fuzz::lvm`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("lvm", ultar_fuzz::lvm::seeds), |data: &[u8]| {
    ultar_fuzz::lvm::run(data)
});
