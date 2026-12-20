#![no_main]
//! Fuzz target `bus`: see `ultar_fuzz::bus`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("bus", ultar_fuzz::bus::seeds), |data: &[u8]| {
    ultar_fuzz::bus::run(data)
});
