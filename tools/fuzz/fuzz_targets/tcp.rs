#![no_main]
//! Fuzz target `tcp`: see `ultar_fuzz::tcp`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("tcp", ultar_fuzz::tcp::seeds), |data: &[u8]| {
    ultar_fuzz::tcp::run(data)
});
