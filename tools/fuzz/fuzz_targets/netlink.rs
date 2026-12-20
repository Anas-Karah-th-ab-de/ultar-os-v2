#![no_main]
//! Fuzz target `netlink`: see `ultar_fuzz::netlink`.

use libfuzzer_sys::fuzz_target;

fuzz_target!(init: ultar_fuzz::seed::write("netlink", ultar_fuzz::netlink::seeds), |data: &[u8]| {
    ultar_fuzz::netlink::run(data)
});
