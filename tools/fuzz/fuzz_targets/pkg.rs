#![no_main]
//! Fuzz target `pkg`: see `ultar_fuzz::pkg`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("pkg", ultar_fuzz::pkg::seeds), |data: &[u8]| {
    ultar_fuzz::pkg::run(data)
});
