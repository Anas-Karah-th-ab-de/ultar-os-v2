#![no_main]
//! Fuzz target `verity`: see `ultar_fuzz::verity`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("verity", ultar_fuzz::verity::seeds), |data: &[u8]| {
    ultar_fuzz::verity::run(data)
});
