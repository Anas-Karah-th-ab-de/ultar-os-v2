//! Helpers of the tests of "Pack…" (`pack.rs`, `pack_dense.rs`): a folder to pack, packing it, and
//! what has to come out again.
use super::*;
use ultar_files::fs::archive::{pack, How};
use ultar_files::fs::copy::{Cancel, Job, Progress, Report};

pub const WORD: &str = "Grüße 7 مرحبا";

pub fn run(root: &Root, f: impl FnOnce(&mut Job<'_>, &Fs) -> Report) -> Report {
    let fs = root.fs();
    let mut sink = |_: Progress| {};
    let mut job = Job::new(&fs, Cancel::default(), &mut sink);
    f(&mut job, &fs)
}

/// Bytes that do not pack to nothing.
pub fn noise(len: usize) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend(x.to_le_bytes());
    }
    out.truncate(len);
    out
}

/// A folder with everything that can go wrong in a name or a size.
pub fn filled() -> Root {
    let root = Root::new();
    root.write("documents/Reise/عقود/a.txt", b"alpha");
    root.write("documents/Reise/Bild.raw", &noise(700_000));
    root.write("documents/Reise/leer.txt", b"");
    root.write("documents/c.txt", &b"gamma\n".repeat(40_000));
    std::fs::create_dir_all(root.path("documents/Reise/empty")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", root.path("documents/Reise/link")).unwrap();
    root
}

pub fn packed(root: &Root, name: &str, how: &How) -> Report {
    let docs = loc(AreaId::Documents, &[]);
    let sources = ["Reise", "c.txt"].map(|n| loc(AreaId::Documents, &[n]));
    run(root, |job, fs| pack(job, fs, &sources, (&docs, name), how))
}

pub fn same(root: &Root, name: &str, below: &str) {
    let read = |rel: &str| std::fs::read(root.path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    for file in [
        "Reise/عقود/a.txt",
        "Reise/Bild.raw",
        "Reise/leer.txt",
        "c.txt",
    ] {
        let (from, back) = (
            format!("documents/{file}"),
            format!("documents/{below}/{file}"),
        );
        assert!(read(&from) == read(&back), "{name}: {file}");
    }
    let folder = root.path(&format!("documents/{below}/Reise"));
    assert!(folder.join("empty").is_dir() && !exists(&folder.join("link")));
}
