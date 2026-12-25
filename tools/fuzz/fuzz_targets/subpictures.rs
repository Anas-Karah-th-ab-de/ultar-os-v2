#![no_main]
//! Fuzz target `subpictures`: see `ultar_fuzz::subpictures`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("subpictures", ultar_fuzz::subpictures::seeds), |data: &[u8]| {
    ultar_fuzz::subpictures::run(data)
});
