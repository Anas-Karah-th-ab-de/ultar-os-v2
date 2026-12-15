//! Tests of `fbdev.rs`.

use super::*;

fn var(width: u32, height: u32, red: u32, blue: u32) -> [u32; 40] {
    let mut v = [0u32; 40];
    v[0] = width;
    v[1] = height;
    v[6] = 32;
    v[8] = red;
    v[14] = blue;
    v
}

#[test]
fn a_16_bit_screen_is_asked_for_bgrx() {
    let mut v = var(1280, 720, 11, 0);
    v[6] = 16;
    v[4] = 3;
    let asked = var_xrgb8888(v);
    let g = FbGeometry::from_screeninfo(&asked, 1280 * 4).unwrap();
    assert_eq!((g.width, g.height, g.swap_red_blue), (1280, 720, false));
    assert_eq!((asked[17], asked[18], asked[4]), (24, 8, 3));
    assert_eq!(asked[ACTIVATE_WORD], FB_ACTIVATE_NOW_FORCE);
    // a driver that reports no layout at all is refused until it was asked
    assert!(FbGeometry::from_screeninfo(&var(1280, 720, 0, 0), 1280 * 4).is_err());
}

#[test]
fn a_screen_that_is_not_32_bit_ready_is_set_up() {
    let v = var(1280, 720, 16, 0);
    assert!(needs_setup(&v, 2560));
    assert!(!needs_setup(&v, 5120));
    let mut v16 = v;
    v16[6] = 16;
    assert!(needs_setup(&v16, 5120));
}

#[test]
fn geometry_is_validated() {
    let g = FbGeometry::from_screeninfo(&var(4, 2, 16, 0), 32).unwrap();
    assert!(!g.swap_red_blue);
    assert_eq!(g.origin, 0);
    let mut panned = var(4, 2, 16, 0);
    panned[4] = 2;
    panned[5] = 3;
    assert_eq!(
        FbGeometry::from_screeninfo(&panned, 32).unwrap().origin,
        3 * 32 + 8
    );
    assert!(
        FbGeometry::from_screeninfo(&var(4, 2, 0, 16), 16)
            .unwrap()
            .swap_red_blue
    );
    let mut bits16 = var(4, 2, 16, 0);
    bits16[6] = 16;
    assert_eq!(
        FbGeometry::from_screeninfo(&bits16, 32),
        Err(GfxError::UnsupportedFormat)
    );
    assert_eq!(
        FbGeometry::from_screeninfo(&var(4, 2, 8, 0), 32),
        Err(GfxError::UnsupportedFormat)
    );
    assert_eq!(
        FbGeometry::from_screeninfo(&var(4, 2, 16, 0), 8),
        Err(GfxError::InvalidArgument)
    );
    assert_eq!(
        FbGeometry::from_screeninfo(&var(0, 2, 16, 0), 32),
        Err(GfxError::InvalidArgument)
    );
}

#[test]
fn only_damaged_rows_are_written_with_channel_swap() {
    let geometry = FbGeometry {
        width: 4,
        height: 3,
        line_bytes: 20,
        swap_red_blue: true,
        origin: 0,
    };
    let pixels: Vec<u8> = (0..48).collect();
    let frame = FrameView::new(Size::new(4, 3), 16, PixelFormat::Xrgb8888, &pixels).unwrap();
    let mut screen = [0u8; 60];
    let mut scratch = Vec::new();
    write_damage(
        &geometry,
        &frame,
        &[Rect::new(1, 1, 2, 1), Rect::new(10, 10, 1, 1)],
        &mut scratch,
        |offset, bytes| {
            let o = offset as usize;
            screen[o..o + bytes.len()].copy_from_slice(bytes);
            Ok(())
        },
    )
    .unwrap();
    // Row 1, pixels 1 and 2: source bytes 20..28, red and blue swapped.
    assert_eq!(&screen[24..32], &[22, 21, 20, 23, 26, 25, 24, 27]);
    assert!(screen[..24].iter().all(|&b| b == 0));
    assert!(screen[32..].iter().all(|&b| b == 0));
    // Empty damage = everything.
    let mut writes = 0;
    write_damage(&geometry, &frame, &[], &mut scratch, |_, _| {
        writes += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(writes, 3);
}

#[test]
fn a_switch_asks_for_size_and_refresh_from_the_origin() {
    let mut now = var(1920, 1080, 16, 0);
    now[4] = 8;
    now[5] = 2;
    now[REFRESH_WORD] = 60_000;
    let v = var_for(now, DisplayMode::new(1280, 1024, 75));
    assert_eq!(&v[..6], &[1280, 1024, 1280, 1024, 0, 0]);
    assert_eq!(v[6], 32, "pixel format kept");
    assert_eq!(v[8], 16);
    assert_eq!(v[REFRESH_WORD], 75_000);
}

#[test]
fn the_running_mode_is_not_switched_again() {
    let fhd = Size::new(1920, 1080);
    assert!(is_running(DisplayMode::new(1920, 1080, 60), fhd, 60_000));
    assert!(is_running(DisplayMode::new(1920, 1080, 60), fhd, 0));
    assert!(!is_running(DisplayMode::new(1920, 1080, 75), fhd, 60_000));
    assert!(!is_running(DisplayMode::new(1280, 720, 60), fhd, 60_000));
}

#[test]
fn the_screen_number_comes_from_the_path() {
    assert_eq!(index_of(Path::new("/dev/fb0")), 0);
    assert_eq!(index_of(Path::new("/dev/fb1")), 1);
    assert_eq!(index_of(Path::new("/tmp/fake")), 0);
}

#[test]
fn missing_device_is_reported() {
    let missing = Path::new("/dev/ultar-no-such-fb");
    assert_eq!(FbDev::open(Some(missing)).err(), Some(GfxError::NoDevice));
}

#[test]
fn the_screen_calls_fail_cleanly_on_a_regular_file() {
    let path = std::env::temp_dir().join(format!("hal-fbcalls-{}", std::process::id()));
    std::fs::write(&path, b"").unwrap();
    let file = File::open(&path).unwrap();
    let enotty = Some(GfxError::Sys(25));
    assert_eq!(get_var(&file).err(), enotty);
    assert_eq!(get_fix(&file).err(), enotty);
    assert_eq!(blank(&file, FB_BLANK_UNBLANK).err(), enotty);
    assert_eq!(pan(&file, &mut [0; 40]).err(), enotty);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn the_line_length_sits_behind_smem_start() {
    // 16 bytes id, `smem_start` (8 bytes on 64-bit targets, 4 on 32-bit ones), five u32,
    // three u16 and the padding to the next u32.
    #[cfg(target_pointer_width = "64")]
    let at = 48;
    #[cfg(target_pointer_width = "32")]
    let at = 44;
    let mut fix = [0u8; 80];
    fix[at..at + 4].copy_from_slice(&4320u32.to_ne_bytes());
    assert_eq!(line_length(&fix), 4320);
}
