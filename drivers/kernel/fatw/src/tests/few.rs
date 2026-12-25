//! How many requests a folder and a file take: the kernel lets nobody else at a file while it waits for them.

use super::*;

/// Clusters that lie side by side come with one request, for a folder as for a file. Every name that is looked up reads its
/// whole folder: cluster by cluster this one took a hundred requests (FAT with clusters of 512 bytes), the file 782.
#[test]
fn a_folder_and_a_file_come_in_few_requests() {
    for kind in ["fat32", "exfat"] {
        let p = volume(&format!("few-{kind}"), kind, 64);
        let mut d = Img::open(&p);
        let (mut v, _) = on_again(kind, &mut d);
        both!(&mut v, v => v.mkdir(&mut d, "Kamera", NOW)).unwrap();
        for i in 0..400 {
            let name = format!("Kamera/Ein Foto aus dem Urlaub {i:03}.jpg");
            v.write(&mut d, &name, b"");
        }
        let film = big(400_000, 4);
        v.write(&mut d, "Kamera/film.bin", &film);
        let before = d.asked;
        let there = both!(&v, v => v.list(&mut d, "Kamera")).unwrap();
        let folder = d.asked - before;
        assert_eq!(there.len(), 401, "{kind}");
        assert!(folder <= 4, "{kind}: the folder took {folder} requests");
        let before = d.asked;
        assert!(v.read(&mut d, "Kamera/film.bin") == film, "{kind}");
        let file = d.asked - before;
        assert!(file <= 8, "{kind}: the file took {file} requests");
        clean(&p, kind);
    }
}
