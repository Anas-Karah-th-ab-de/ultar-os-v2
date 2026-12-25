#![no_main]
//! Fuzz target `pdf`: see `ultar_fuzz::pdf`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("pdf", ultar_fuzz::pdf::seeds), |data: &[u8]| {
    ultar_fuzz::pdf::run(data)
});
