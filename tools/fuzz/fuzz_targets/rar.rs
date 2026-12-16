#![no_main]
//! Fuzz target `rar`: see `ultar_fuzz::rar`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("rar", ultar_fuzz::rar::seeds), |data: &[u8]| {
    ultar_fuzz::rar::run(data)
});
