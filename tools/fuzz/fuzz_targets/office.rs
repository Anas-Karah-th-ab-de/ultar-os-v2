#![no_main]
//! Fuzz target `office`: see `ultar_fuzz::office`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("office", ultar_fuzz::office::seeds), |data: &[u8]| {
    ultar_fuzz::office::run(data)
});
