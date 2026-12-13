//! Checks the vendor driver on the device: API handshake, cores, memory (allocate, map, write,
//! read back, free) and a session of the emulation that starts and stops its event thread.
//! Exit code 0 only if every step passed.

use ultar_hal_mali::device::Mali;
use ultar_hal_mali::emu::{Backend, Emulator};
use ultar_hal_mali::lima;

/// Maps a buffer of the emulation for the CPU (through its dma-buf).
fn map(e: &Emulator<Mali>, h: u32) -> Option<&'static mut [u32]> {
    let (_, off) = e.gem_info(h).ok()?;
    let (fd, size) = e.map_target(off)?;
    // SAFETY: mapping the buffer's dma-buf; it lives until the probe ends.
    let p = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            size as usize,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd,
            0,
        )
    };
    // SAFETY: the mapping is `size` bytes.
    (p != libc::MAP_FAILED)
        .then(|| unsafe { std::slice::from_raw_parts_mut(p.cast::<u32>(), size as usize / 4) })
}

/// A fragment job without polygons through the Lima interface: every 16x16 tile starts with the
/// clear colour and is written back, the tiles shared between the chip's cores as Mesa lima
/// does. Returns (milliseconds from submit to done, every pixel right).
fn pp_clear(e: &Emulator<Mali>, w: u32, h: u32, colour: u32) -> Result<(f64, bool), String> {
    let cores = e
        .get_param(lima::PARAM_NUM_PP)
        .map_err(|e| format!("cores {e}"))? as usize;
    let (tw, th) = (w.div_ceil(16), h.div_ceil(16));
    let tiles = (tw * th) as usize;
    let per = (tiles / cores + 2) * 16;
    let stream = e
        .gem_create((per * cores) as u32 + 64, 0)
        .map_err(|x| format!("stream {x}"))?;
    let rsw = e.gem_create(4096, 0).map_err(|x| format!("rsw {x}"))?;
    // render targets are whole tiles high, as Mesa lima allocates them (lima_resource.c): the last,
    // partly visible tile row is written back in full
    let target = e
        .gem_create(w * th * 16 * 4, 0)
        .map_err(|x| format!("target {x}"))?;
    let (sva, _) = e.gem_info(stream).unwrap();
    let (rva, _) = e.gem_info(rsw).unwrap();
    let (tva, _) = e.gem_info(target).unwrap();
    let (s, r, px) = (
        map(e, stream).ok_or("map stream")?,
        map(e, rsw).ok_or("map rsw")?,
        map(e, target).ok_or("map target")?,
    );
    px.iter_mut().for_each(|p| *p = 0x1111_1111);
    // Mesa lima's frame render state and clear program
    let clear = [
        0x0002_0425u32,
        0x0000_000c,
        0x01e0_07cf,
        0xb000_0000,
        0x0000_05f5,
        0,
        0,
        0,
    ];
    r[16..24].copy_from_slice(&clear);
    r[8] = 0x0000_f008;
    r[9] = rva + 0x40;
    r[13] = 0x100;
    let mut frame = lima::M400PpFrame {
        num_pp: cores as u32,
        ..Default::default()
    };
    let mut idx = vec![0usize; cores];
    for t in 0..tiles {
        let c = t % cores;
        let base = c * per / 4;
        let (x, y) = (t as u32 % tw, t as u32 / tw);
        s[base + idx[c]] = 0;
        s[base + idx[c] + 1] = 0xB800_0000 | x | (y << 8);
        idx[c] += 2;
    }
    for c in 0..cores {
        let base = c * per / 4;
        s[base + idx[c]..base + idx[c] + 4].copy_from_slice(&[0, 0xBC00_0000, 0, 0]);
        frame.plbu_array_address[c] = sva + (c * per) as u32;
    }
    let f = &mut frame.frame;
    f[1] = rva;
    f[3] = 0x2;
    f[4] = 0xff_ffff;
    f[6..10].copy_from_slice(&[colour; 4]);
    // bounding box, origin_x and origin_y as Mesa lima sets them (lima_job.c)
    f[10] = w;
    f[11] = h;
    f[16] = 1;
    f[17] = h * 2;
    f[18] = 0x77;
    f[19] = 1;
    // tile blocking as Mesa lima computes it (lima_job.c, plb_max_blk 512 on the Mali-400)
    let (mut bw, mut bh, mut sw, mut sh) = (tw, th, 0u32, 0u32);
    while bw * bh > 512 || bw > 127 || bh > 127 {
        if bw >= bh || bw > 127 {
            bw = bw.div_ceil(2);
            sw += 1;
        } else {
            bh = bh.div_ceil(2);
            sh += 1;
        }
    }
    f[20] = sw | (sh << 16) | (sw.min(sh).min(2) << 28);
    f[21] = 0xE0C;
    f[22] = 0x8888;
    frame.wb[..6].copy_from_slice(&[2, tva, 3, 0, 0, w * 4 / 8]);
    let bytes = unsafe {
        std::slice::from_raw_parts(
            (&frame as *const lima::M400PpFrame).cast::<u8>(),
            std::mem::size_of::<lima::M400PpFrame>(),
        )
    };
    let bos = [
        lima::SubmitBo {
            handle: stream,
            flags: lima::SUBMIT_BO_READ,
        },
        lima::SubmitBo {
            handle: rsw,
            flags: lima::SUBMIT_BO_READ,
        },
        lima::SubmitBo {
            handle: target,
            flags: lima::SUBMIT_BO_WRITE,
        },
    ];
    let t = std::time::Instant::now();
    e.submit(lima::PIPE_PP, &bos, bytes, [0; 2], 0)
        .map_err(|x| format!("submit {x}"))?;
    e.wait_bo(target, false, ultar_hal_mali::emu::now_ns() + 5_000_000_000)
        .map_err(|x| format!("wait {x}"))?;
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let failed = e.failed_jobs();
    let bad = px[..(w * h) as usize].iter().position(|p| *p != colour);
    let ok = failed == 0 && bad.is_none();
    if !ok {
        let n = px[..(w * h) as usize]
            .iter()
            .filter(|p| **p != colour)
            .count();
        println!(
            "     failed jobs {failed} (status {:#x}), wrong pixels {n}, first at {:?} = {:#x?}",
            e.last_failure(),
            bad.map(|i| (i as u32 % w, i as u32 / w)),
            bad.map(|i| px[i])
        );
    }
    for b in [stream, rsw, target] {
        let _ = e.gem_close(b);
    }
    Ok((ms, ok))
}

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
            let ion = m.has_ion();
            let e = Emulator::new(m);
            let cores = e.get_param(lima::PARAM_NUM_PP);
            let bo = e.gem_create(1 << 20, 0);
            let info = bo.and_then(|h| e.gem_info(h));
            all &= step(
                "emulation: 1 MiB buffer",
                info.is_ok(),
                format!("ion {ion}, cores {cores:?}, {info:x?}"),
            );
            if let (Ok(h), Ok((_, off))) = (bo, info) {
                if let Some((fd, size)) = e.map_target(off) {
                    // SAFETY: mapping the buffer's dma-buf.
                    let p = unsafe {
                        libc::mmap(
                            std::ptr::null_mut(),
                            size as usize,
                            libc::PROT_READ | libc::PROT_WRITE,
                            libc::MAP_SHARED,
                            fd,
                            0,
                        )
                    };
                    let ok = p != libc::MAP_FAILED;
                    if ok {
                        // SAFETY: the mapping is `size` bytes.
                        let s = unsafe {
                            std::slice::from_raw_parts_mut(p.cast::<u32>(), size as usize / 4)
                        };
                        s.iter_mut().enumerate().for_each(|(i, w)| *w = i as u32);
                        all &= step(
                            "emulation: map dma-buf buffer",
                            s[1000] == 1000,
                            format!("{p:?}"),
                        );
                        // SAFETY: our mapping.
                        unsafe { libc::munmap(p, size as usize) };
                    } else {
                        all &= step(
                            "emulation: map dma-buf buffer",
                            false,
                            std::io::Error::last_os_error().to_string(),
                        );
                    }
                    let out = e.prime_handle_to_fd(h);
                    let back = out.and_then(|fd| e.prime_fd_to_handle(fd));
                    let again = out.and_then(|fd| e.prime_fd_to_handle(fd));
                    all &= step(
                        "emulation: export, import twice",
                        back.is_ok() && back == again,
                        format!("{out:?} {back:?} {again:?}"),
                    );
                    if let Ok(b) = back {
                        let _ = e.gem_close(b);
                    }
                    if let Ok(fd) = out {
                        // SAFETY: the exported descriptor is ours.
                        unsafe { libc::close(fd) };
                    }
                }
                all &= step(
                    "emulation: close buffer",
                    e.gem_close(h).is_ok(),
                    String::new(),
                );
            }
            for (w, h) in [(64u32, 64u32), (1280, 720), (1920, 1080), (1920, 1088)] {
                match pp_clear(&e, w, h, 0xff00_ff00) {
                    Ok((ms, ok)) => {
                        all &= step(
                            &format!("chip: fragment job {w}x{h} (Lima interface, all cores)"),
                            ok,
                            format!("{ms:.2} ms"),
                        )
                    }
                    Err(x) => all &= step(&format!("chip: fragment job {w}x{h}"), false, x),
                }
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
