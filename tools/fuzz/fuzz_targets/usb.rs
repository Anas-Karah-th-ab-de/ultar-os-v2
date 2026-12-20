#![no_main]
//! Fuzz target `usb`: see `ultar_fuzz::usb`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("usb", ultar_fuzz::usb::seeds), |data: &[u8]| {
    ultar_fuzz::usb::run(data)
});
