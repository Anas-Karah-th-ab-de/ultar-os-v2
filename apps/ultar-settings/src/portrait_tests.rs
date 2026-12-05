use super::*;

fn png_of(w: u32, h: u32, color: png::ColorType, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(color);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    writer.write_image_data(data).unwrap();
    writer.finish().unwrap();
    out
}

fn size_of(png_bytes: &[u8]) -> (u32, u32) {
    let reader = png::Decoder::new(png_bytes).read_info().unwrap();
    (reader.info().width, reader.info().height)
}

/// Noise: the hardest case for the size limit.
fn noise(n: usize) -> Vec<u8> {
    let mut x = 0x2545_f491_u32;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

#[test]
fn a_large_photo_becomes_a_small_square_png_the_service_takes() {
    let (w, h) = (1600, 900);
    let rgba = noise(w * h * 4);
    let sent = prepare(&png_of(w as u32, h as u32, png::ColorType::Rgba, &rgba)).unwrap();
    assert_eq!(size_of(&sent), (EDGE, EDGE));
    assert!(sent.len() <= MAX_PICTURE_BYTES, "{}", sent.len());
    // A small one keeps its size, cut square.
    let small = prepare(&png_of(40, 30, png::ColorType::Rgb, &noise(40 * 30 * 3))).unwrap();
    assert_eq!(size_of(&small), (30, 30));
}

#[test]
fn jpeg_is_taken_too() {
    let (w, h) = (500u16, 700u16);
    let mut jpeg = Vec::new();
    let rgb = noise(w as usize * h as usize * 3);
    jpeg_encoder::Encoder::new(&mut jpeg, 80)
        .encode(&rgb, w, h, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    let sent = prepare(&jpeg).unwrap();
    assert_eq!(size_of(&sent), (EDGE, EDGE));
}

#[test]
fn other_files_and_damaged_pictures_are_refused_without_a_panic() {
    assert_eq!(prepare(b"<svg/>"), Err(PortraitError::Unsupported));
    assert_eq!(prepare(b""), Err(PortraitError::Unsupported));
    let good = png_of(8, 8, png::ColorType::Rgb, &noise(8 * 8 * 3));
    assert_eq!(prepare(&good[..30]), Err(PortraitError::Damaged));
    assert_eq!(
        prepare(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]),
        Err(PortraitError::Damaged)
    );
    // Too wide to decode: refused from the header.
    let mut wide = good.clone();
    wide[16..20].copy_from_slice(&9000u32.to_be_bytes());
    assert!(prepare(&wide).is_err());
    // Flipped bytes anywhere: an answer, never a panic.
    let mut x = 7u64;
    for _ in 0..500 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let mut b = good.clone();
        let at = (x % b.len() as u64) as usize;
        b[at] = (x >> 32) as u8;
        let _ = prepare(&b);
    }
    for e in [
        PortraitError::Unsupported,
        PortraitError::TooLarge,
        PortraitError::Damaged,
    ] {
        assert!(e.key().starts_with("app.settings.users.picture."));
    }
}
