use super::*;
use std::os::unix::fs::PermissionsExt;

const K1: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB pc";

fn ordner(name: &str, mode: u32) -> (Orte, PathBuf) {
    let dir = std::env::temp_dir().join(format!("orte-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    (Orte::unter(&dir), dir)
}

fn mit_schluessel(o: &Orte, mode: u32) {
    std::fs::write(o.liste(), format!("{K1}\n")).unwrap();
    std::fs::set_permissions(o.liste(), std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn geschlossener_ordner_zaehlt() {
    let (o, dir) = ordner("zu", 0o700);
    mit_schluessel(&o, 0o600);
    std::fs::write(dir.join("an"), b"").unwrap();
    std::fs::write(dir.join("port"), b"2345\n").unwrap();
    assert_eq!(o.mangel(), None);
    assert!(o.eingeschaltet());
    assert_eq!(o.port(), 2345);
    assert_eq!(o.schluessel().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn offener_ordner_zaehlt_nicht() {
    for mode in [0o750, 0o705, 0o777] {
        let (o, dir) = ordner(&format!("offen-{mode:o}"), mode);
        mit_schluessel(&o, 0o600);
        std::fs::write(dir.join("an"), b"").unwrap();
        std::fs::write(dir.join("port"), b"2345\n").unwrap();
        assert!(
            o.mangel().unwrap().contains("Gruppe oder andere"),
            "{mode:o}"
        );
        assert!(!o.eingeschaltet(), "{mode:o}: `an` does not count");
        assert_eq!(o.port(), STANDARD_PORT, "{mode:o}: `port` does not count");
        assert!(
            o.schluessel().is_empty(),
            "{mode:o}: the list does not count"
        );
        assert!(
            o.schalten(true).is_err(),
            "{mode:o}: not switched on into it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn fremder_besitzer_zaehlt_nicht() {
    let (mut o, dir) = ordner("fremd", 0o700);
    mit_schluessel(&o, 0o600);
    std::fs::write(dir.join("an"), b"").unwrap();
    if effective_uid() == 0 {
        // root's own folder would be handed over (below): another user's is not
        std::os::unix::fs::lchown(&dir, Some(4242), None).unwrap();
    }
    o.besitzer = o.besitzer.wrapping_add(1);
    assert!(o.mangel().unwrap().contains("Besitzer"));
    assert!(!o.eingeschaltet());
    assert!(o.schluessel().is_empty());
    assert!(o.hinzu(&PublicKey::from_openssh(K1).unwrap()).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verknuepfung_statt_ordner_zaehlt_nicht() {
    let (echt, dir) = ordner("echt", 0o700);
    mit_schluessel(&echt, 0o600);
    std::fs::write(dir.join("an"), b"").unwrap();
    let link = dir.with_file_name(format!("orte-{}-link", std::process::id()));
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&dir, &link).unwrap();
    let o = Orte::unter(&link);
    assert!(o.mangel().unwrap().contains("kein echter Ordner"));
    assert!(!o.eingeschaltet());
    assert!(o.schluessel().is_empty());
    let _ = std::fs::remove_file(&link);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn offene_oder_verknuepfte_liste_zaehlt_nicht() {
    let (o, dir) = ordner("liste", 0o700);
    mit_schluessel(&o, 0o644);
    assert!(o.liste_mangel().is_some());
    assert!(
        o.schluessel().is_empty(),
        "a list others can read is not trusted"
    );
    // a new key replaces such a list (never extends it) and leaves it closed
    o.hinzu(&PublicKey::from_openssh(K1).unwrap()).unwrap();
    assert_eq!(o.liste_mangel(), None);
    assert_eq!(
        std::fs::metadata(o.liste()).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(o.schluessel().len(), 1);
    // a link at the list's place
    let ziel = dir.join("woanders");
    std::fs::rename(o.liste(), &ziel).unwrap();
    std::os::unix::fs::symlink(&ziel, o.liste()).unwrap();
    assert!(o.liste_mangel().unwrap().contains("keine echte Datei"));
    assert!(o.schluessel().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aus_zaehlt_immer_und_folgt_keiner_verknuepfung() {
    let (o, dir) = ordner("aus", 0o755);
    std::fs::write(o.abbild.clone(), b"").unwrap();
    assert!(
        o.eingeschaltet(),
        "the image switch does not need the folder"
    );
    let opfer = dir.with_file_name(format!("orte-{}-opfer", std::process::id()));
    std::fs::write(&opfer, b"bleibt").unwrap();
    std::os::unix::fs::symlink(&opfer, dir.join("aus")).unwrap();
    assert!(
        o.schalten(false).is_err(),
        "a link at `aus` is not written through"
    );
    assert_eq!(std::fs::read(&opfer).unwrap(), b"bleibt");
    std::fs::remove_file(dir.join("aus")).unwrap();
    o.schalten(false).unwrap();
    assert!(!o.eingeschaltet(), "off counts in any folder");
    let _ = std::fs::remove_file(&opfer);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn neuer_ordner_ist_geschlossen() {
    let dir = std::env::temp_dir().join(format!("orte-{}-neu", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let o = Orte::unter(&dir);
    o.schalten(true).unwrap();
    let m = std::fs::metadata(&dir).unwrap();
    assert_eq!(m.permissions().mode() & 0o777, 0o700);
    assert_eq!(o.mangel(), None);
    assert!(o.eingeschaltet());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn kein_startparameter_schaltet_ein() {
    // `ultar.entwickler=1` on the kernel command line opened the access in user space only; the
    // kernel never followed it, and a boot entry must not open a network door.
    let quelle = include_str!("orte.rs");
    assert!(!quelle.contains(concat!("ultar.entwickler", "=1")));
    assert!(!quelle.contains(concat!("cmd", "line")));
}

#[test]
fn ordner_von_root_geht_an_den_besitzer() {
    // only root hands a folder over (as root on the device); elsewhere nothing to check
    if effective_uid() != 0 {
        return;
    }
    let (mut o, dir) = ordner("von-root", 0o755);
    o.besitzer = BESITZER;
    mit_schluessel(&o, 0o644);
    let fremd = dir.join("fremd");
    std::os::unix::fs::symlink("/etc/hostname", &fremd).unwrap();
    assert!(o.mangel().is_some(), "root 0755 does not count");
    o.schalten(true).unwrap();
    let m = std::fs::symlink_metadata(&dir).unwrap();
    assert_eq!((m.uid(), m.mode() & 0o777), (BESITZER, 0o700));
    let l = std::fs::symlink_metadata(o.liste()).unwrap();
    assert_eq!((l.uid(), l.mode() & 0o777), (BESITZER, 0o600));
    assert_eq!(
        std::fs::symlink_metadata(&fremd).unwrap().uid(),
        0,
        "a link is left alone"
    );
    assert!(o.eingeschaltet());
    assert_eq!(o.schluessel().len(), 1);
    // a folder of another user is never taken over
    std::os::unix::fs::lchown(&dir, Some(4242), None).unwrap();
    assert!(o.schalten(true).is_err());
    assert_eq!(std::fs::symlink_metadata(&dir).unwrap().uid(), 4242);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn kein_auslieferungsabbild_schaltet_ein() {
    // SECURITY-AUDIT S-03: off by default in every edition, the server too. Only test images
    // (tools/kern-test) carry the image switch; the image builders never write a switch.
    for (name, text) in [
        (
            "make-vmware.sh",
            include_str!("../../../../tools/vm/make-vmware.sh"),
        ),
        (
            "build-release.sh",
            include_str!("../../../../tools/release/build-release.sh"),
        ),
        (
            "build-a30.sh",
            include_str!("../../../../tools/release/build-a30.sh"),
        ),
    ] {
        for z in text.lines().filter(|z| !z.trim_start().starts_with('#')) {
            assert!(
                !z.contains("etc/ultar/entwickler") && !z.contains("entwickler/an"),
                "{name}: {z}"
            );
        }
    }
}
