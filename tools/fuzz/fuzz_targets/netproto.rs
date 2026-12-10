#![no_main]
//! Fuzz target `netproto`: see `ultar_fuzz::netproto`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("netproto", ultar_fuzz::netproto::seeds), |data: &[u8]| {
    ultar_fuzz::netproto::run(data)
});
