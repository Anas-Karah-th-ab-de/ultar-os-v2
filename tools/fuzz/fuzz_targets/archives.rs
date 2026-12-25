#![no_main]
//! Fuzz target `archives`: see `ultar_fuzz::archives`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("archives", ultar_fuzz::archives::seeds), |data: &[u8]| {
    ultar_fuzz::archives::run(data)
});
