//! Checks the vendor driver on the device: API handshake, cores, memory (allocate, map, write,
//! read back, free) and a session of the emulation that starts and stops its event thread.
//! Exit code 0 only if every step passed.

use ultar_hal_mali::device::Mali;
use ultar_hal_mali::emu::{Backend, Emulator};
use ultar_hal_mali::lima;

fn step(name: &str, ok: bool, detail: String) -> bool {
    println!("{} {name}: {detail}", if ok { "ok  " } else { "FAIL" });
    ok
}

fn main() {
    let mut all = true;
    let mali = match Mali::open() {
        Ok(m) => m,
        Err(e) => {
            step(
                "open /dev/mali + API 900",
                false,
                std::io::Error::from_raw_os_error(e).to_string(),
            );
            std::process::exit(1);
        }
    };
    let (gp, pp) = mali.total_versions();
    all &= step(
        "open /dev/mali + API 900",
        true,
        format!("pp cores {}, gp {gp:#x}, pp {pp:#x}", mali.pp_cores()),
    );

    let va = ultar_hal_mali::vaspace::BASE;
    let size = 64 * 1024u32;
    let r = mali.alloc(va, size);
    all &= step("allocate 64 KiB", r.is_ok(), format!("{va:#x} {r:?}"));
    if r.is_ok() {
        // SAFETY: mapping our allocation through the vendor driver (offset = address).
        let p = unsafe {
            libc::mmap64(
                std::ptr::null_mut(),
                size as usize,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                mali.fd(),
                libc::off64_t::from(va),
            )
        };
        let mapped = p != libc::MAP_FAILED;
        all &= step("map it", mapped, format!("{p:?}"));
        if mapped {
            let words = size as usize / 4;
            // SAFETY: the mapping is `size` bytes.
            let s = unsafe { std::slice::from_raw_parts_mut(p.cast::<u32>(), words) };
            for (i, w) in s.iter_mut().enumerate() {
                *w = 0x5a5a_0000 ^ i as u32;
            }
            let good = s
                .iter()
                .enumerate()
                .all(|(i, w)| *w == 0x5a5a_0000 ^ i as u32);
            all &= step("write and read back", good, format!("{words} words"));
            // SAFETY: our mapping.
            unsafe { libc::munmap(p, size as usize) };
        }
        let r = mali.free(va);
        all &= step("free", r.is_ok(), format!("{r:?}"));
    }
    drop(mali);

    match Mali::open() {
        Ok(m) => {
            let e = Emulator::new(m);
            let cores = e.get_param(lima::PARAM_NUM_PP);
            let bo = e.gem_create(1 << 20, 0);
            let info = bo.and_then(|h| e.gem_info(h));
            all &= step(
                "emulation: 1 MiB buffer",
                info.is_ok(),
                format!("cores {cores:?}, {info:x?}"),
            );
            if let Ok(h) = bo {
                all &= step(
                    "emulation: close buffer",
                    e.gem_close(h).is_ok(),
                    String::new(),
                );
            }
            let t = std::time::Instant::now();
            drop(e);
            all &= step(
                "emulation: event thread stops",
                t.elapsed().as_secs() < 2,
                format!("{:?}", t.elapsed()),
            );
        }
        Err(e) => all &= step("second session", false, format!("{e}")),
    }
    std::process::exit(if all { 0 } else { 1 });
}
