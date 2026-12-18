use super::*;

#[test]
fn modes_put_the_wish_first_and_fit_the_memory() {
    let bytes = bytes_of((1920, 1080));
    let m = modes((1600, 900), bytes);
    assert_eq!(m[0], (1600, 900));
    assert!(m.iter().all(|x| bytes_of(*x) <= bytes));
    assert!(!m.contains(&(2560, 1440)));
    assert_eq!(m.iter().filter(|x| **x == (1600, 900)).count(), 1);
    assert_eq!(modes((5000, 900), bytes)[0], (640, 480));
    assert_eq!(backing_pages((800, 600)), 2025);
    assert_eq!(backing_pages((3840, 2160)), 8100);
    assert_eq!(backing_pages((4096, 4096)), 8192);
}

#[test]
fn requests_are_laid_out_as_virtio_says() {
    let r = create_2d(1, (1024, 768));
    assert_eq!(r.len(), HDR + 16);
    assert_eq!(kind(&r), CMD_RESOURCE_CREATE_2D);
    assert_eq!(&r[HDR + 8..HDR + 12], &1024u32.to_le_bytes());
    let a = attach_backing(2, 0x1_2345_6000, 4096);
    assert_eq!(a.len(), HDR + 24);
    assert_eq!(&a[HDR + 8..HDR + 16], &0x1_2345_6000u64.to_le_bytes());
    assert_eq!(set_scanout(0, 1, (640, 480)).len(), HDR + 24);
    let t = transfer(1, 1024, 16, 16);
    assert_eq!(t.len(), HDR + 32);
    assert_eq!(&t[HDR + 16..HDR + 24], &(16u64 * 1024 * 4).to_le_bytes());
    assert_eq!(flush(1, 1024, 0, 16).len(), HDR + 24);
    assert_eq!(unref(1).len(), HDR + 8);
    assert_eq!(get_edid(0).len(), HDR + 8);
}

#[test]
fn answers_are_checked() {
    let mut d = vec![0u8; DISPLAY_INFO_LEN];
    d[..4].copy_from_slice(&RESP_OK_DISPLAY_INFO.to_le_bytes());
    let one = HDR + DISPLAY_ONE;
    d[one + 8..one + 12].copy_from_slice(&1600u32.to_le_bytes());
    d[one + 12..one + 16].copy_from_slice(&900u32.to_le_bytes());
    assert_eq!(display_one(&d, 1), None);
    d[one + 16] = 1;
    assert_eq!(display_one(&d, 1), Some((1600, 900)));
    d[one + 8..one + 12].copy_from_slice(&9000u32.to_le_bytes());
    assert_eq!(display_one(&d, 1), None);
    let mut e = vec![0u8; EDID_RESP_LEN];
    e[HDR..HDR + 4].copy_from_slice(&256u32.to_le_bytes());
    assert_eq!(edid_of(&e), None);
    e[HDR + 8..HDR + 16].copy_from_slice(&[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]);
    assert_eq!(edid_of(&e).map(|x| x.len()), Some(128));
    e[HDR + 8 + 126] = 1;
    assert_eq!(edid_of(&e).map(|x| x.len()), Some(256));
    e[HDR..HDR + 4].copy_from_slice(&100u32.to_le_bytes());
    assert_eq!(edid_of(&e), None);
}

#[test]
fn changed_bands_become_runs() {
    let c = [false, true, true, false, true, false];
    assert_eq!(runs(&c), vec![(1, 2), (4, 4)]);
    let many: Vec<bool> = (0..40).map(|i| i % 2 == 0).collect();
    assert_eq!(runs(&many), vec![(0, 38)]);
    assert!(runs(&[false; 4]).is_empty());
    assert_eq!(lines(0, 0, 768), (0, 16));
    assert_eq!(lines(2, 47, 762), (32, 730));
}
