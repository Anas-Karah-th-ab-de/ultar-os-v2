#![no_main]
//! Fuzz target `ics`: see `ultar_fuzz::ics`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("ics", ultar_fuzz::ics::seeds), |data: &[u8]| {
    ultar_fuzz::ics::run(data)
});
