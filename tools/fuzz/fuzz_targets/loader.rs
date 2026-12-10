#![no_main]
//! Fuzz target `loader`: see `ultar_fuzz::loader`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("loader", ultar_fuzz::loader::seeds), |data: &[u8]| {
    ultar_fuzz::loader::run(data)
});
