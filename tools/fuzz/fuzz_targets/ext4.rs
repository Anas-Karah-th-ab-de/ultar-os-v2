#![no_main]
//! Fuzz target `ext4`: see `ultar_fuzz::ext4`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("ext4", ultar_fuzz::ext4::seeds), |data: &[u8]| {
    ultar_fuzz::ext4::run(data)
});
