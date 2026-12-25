#![no_main]
//! Fuzz target `codes`: see `ultar_fuzz::codes`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("codes", ultar_fuzz::codes::seeds), |data: &[u8]| {
    ultar_fuzz::codes::run(data)
});
