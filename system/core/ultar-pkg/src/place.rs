//! Where the payload of an installed package goes ([`crate::install_at`]), and how it gets there.
//!
//! It is unpacked as the app launcher does it (OFFEN-PLAN 2.4): entry by entry from the package
//! file, never in memory as a whole, only directories and regular files, within
//! [`PayloadLimits::APP`]. It first goes into a directory of its own below the root and is taken
//! over from there once the bytes read were the signed ones: a package that is damaged, too large
//! or changed after its check leaves everything that was installed as it was.

use crate::{Manifest, PayloadLimits, StreamedPackage, FONT_DIR, LOCALE_DIR};
use std::io::{Error, ErrorKind, Result as IoResult};
use std::path::{Path, PathBuf};

/// Below the root: the apps' own directories, and beside them what is being unpacked (an id never
/// starts with a dot, [`crate::valid_id`]).
const APPS: &str = "data/ultar/apps";

/// Unpacks the verified `package` with manifest `m` to its place below `root`.
pub(crate) fn put(package: &mut StreamedPackage, m: &Manifest, root: &Path) -> Result<(), String> {
    let id = m.id.as_str();
    match m.kind.as_str() {
        // the payload's paths are rooted (usr/, etc/ …)
        "native" => unpacked(package, id, root, |new| take_over(new, root, root)),
        "locale" => pack(package, id, root, LOCALE_DIR),
        "font" if !valid_script(id) => Err("font pack id is not a script code (ISO 15924)".into()),
        "font" => pack(package, id, root, FONT_DIR),
        "compat-deb" if root != Path::new("/") => {
            Err("compat-deb nur auf dem laufenden System installierbar".into())
        }
        "compat-deb" => own(package, id, root).and_then(|dir| install_deb(&dir)),
        _ => own(package, id, root).map(|_| ()),
    }
}

/// An app's own directory: what else lies there (its data) stays.
fn own(package: &mut StreamedPackage, id: &str, root: &Path) -> Result<PathBuf, String> {
    let dir = root.join(APPS).join(id);
    unpacked(package, id, root, |new| {
        std::fs::create_dir_all(&dir)?;
        take_over(new, &dir, root)
    })?;
    Ok(dir)
}

/// A language pack or a font pack (docs/archiv/integration/sprachpakete.md): only data, in its own
/// folder `<tag>/` (lang.toml, <part>.ftl) or `<Script>/` (font files, licence), replacing an
/// older version; `ultar-i18n` and the text engine of `ultar-ui` read it at run time.
fn pack(package: &mut StreamedPackage, id: &str, root: &Path, folder: &str) -> Result<(), String> {
    let old = root.join(APPS).join(format!(".old-{id}"));
    unpacked(package, id, root, |new| {
        std::fs::create_dir_all(root.join(folder))?;
        replace(new, &root.join(folder).join(id), &old)
    })
}

/// Unpacks into a fresh directory, hands that to `place` and removes what is left of it.
fn unpacked(
    package: &mut StreamedPackage,
    id: &str,
    root: &Path,
    place: impl FnOnce(&Path) -> IoResult<()>,
) -> Result<(), String> {
    let new = root.join(APPS).join(format!(".new-{id}"));
    // of an installation that was cut off
    let _ = std::fs::remove_dir_all(&new);
    std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
    let done = package
        .unpack_payload(&new, PayloadLimits::APP)
        .map_err(|e| format!("Payload entpacken: {e}"))
        .and_then(|()| place(&new).map_err(|e| format!("Payload ablegen: {e}")));
    let _ = std::fs::remove_dir_all(&new);
    done
}

/// Puts the directory `new` in the place of `dir`. The older one is only put aside (`old`) until
/// the new one is there.
fn replace(new: &Path, dir: &Path, old: &Path) -> IoResult<()> {
    let _ = std::fs::remove_dir_all(old);
    let had_one = dir.exists();
    if had_one {
        std::fs::rename(dir, old)?;
    }
    if let Err(e) = move_to(new, dir, dir) {
        if had_one {
            let _ = std::fs::remove_dir_all(dir);
            let _ = std::fs::rename(old, dir);
        }
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(old);
    Ok(())
}

/// Moves everything in `from` over the directory `to`: a directory that is already there stays
/// with whatever else is in it, a file takes the place of the one of its name in one step.
fn take_over(from: &Path, to: &Path, root: &Path) -> IoResult<()> {
    // a link in the system may name a directory outside of `root` (an image that is not running)
    if !to.canonicalize()?.starts_with(root.canonicalize()?) {
        return Err(Error::new(
            ErrorKind::PermissionDenied,
            "outside of the root",
        ));
    }
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type()?.is_dir() && target.is_dir() {
            take_over(&path, &target, root)?;
        } else {
            move_to(&path, &target, root)?;
        }
    }
    Ok(())
}

/// Moves `path` to `target`, also onto another file system (a payload for `/` while `/data` is a
/// partition of its own): there a file is copied beside its place first, so that its name never
/// shows half of it.
fn move_to(path: &Path, target: &Path, root: &Path) -> IoResult<()> {
    match std::fs::rename(path, target) {
        Err(e) if e.kind() == ErrorKind::CrossesDevices => {}
        done => return done,
    }
    if path.is_dir() {
        std::fs::create_dir(target)?;
        return take_over(path, target, root);
    }
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let part: PathBuf = target.with_file_name(format!(".{name}.upkg"));
    let copied = std::fs::copy(path, &part)
        .and_then(|_| std::fs::File::open(&part)?.sync_all())
        .and_then(|()| std::fs::rename(&part, target));
    if copied.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    copied
}

/// `true` for an ISO 15924 script code: four ASCII letters, the first upper case (`Hebr`).
fn valid_script(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 4 && b[0].is_ascii_uppercase() && b[1..].iter().all(u8::is_ascii_lowercase)
}

/// Hands the .deb of the package, unpacked in `dir`, to the Ubuntu area.
fn install_deb(dir: &Path) -> Result<(), String> {
    let mut files = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path());
    let deb = files
        .find(|p| p.extension().is_some_and(|x| x == "deb"))
        .ok_or("kein .deb im Paket")?;
    let st = std::process::Command::new("/usr/bin/ultar-compat")
        .args(["dpkg", "-i"])
        .arg(&deb)
        .status()
        .map_err(|e| format!("ultar-compat: {e}"))?;
    if st.success() {
        Ok(())
    } else {
        Err("dpkg-Installation fehlgeschlagen".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{keygen, open_stream, pack_payload, sign_payload, StreamLimits};

    /// A signed package of kind `kind` whose payload is `files`, and the directory of its key.
    fn package(dir: &Path, kind: &str, files: &[(&str, &str)]) -> (PathBuf, PathBuf) {
        let (private, public) = keygen();
        let (src, keys, uap) = (dir.join("src"), dir.join("keys"), dir.join("p.uap"));
        let _ = std::fs::remove_dir_all(&src);
        std::fs::create_dir_all(&keys).unwrap();
        std::fs::write(keys.join("acme.ed25519"), public).unwrap();
        for (name, text) in files {
            let path = src.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let manifest = format!("id = \"fa\"\nname = \"T\"\nversion = \"1\"\nkind = \"{kind}\"\n");
        let payload = pack_payload(&src).unwrap();
        sign_payload(manifest.as_bytes(), &payload, &uap, &private).unwrap();
        (uap, keys)
    }

    /// Checks `uap`, lets `change` change the file, and then puts the payload to its place.
    fn put_after(dir: &Path, uap: &Path, keys: &Path, change: impl Fn(&mut [u8])) -> bool {
        let limits = StreamLimits::up_to(u64::MAX);
        let (_, mut package) = open_stream(uap, &[keys], limits).unwrap();
        let mut bytes = std::fs::read(uap).unwrap();
        change(&mut bytes);
        std::fs::write(uap, &bytes).unwrap();
        let text = String::from_utf8(package.manifest.bytes.clone()).unwrap();
        let manifest: Manifest = toml::from_str(&text).unwrap();
        put(&mut package, &manifest, &dir.join("root")).is_ok()
    }

    /// The names in `dir`, hidden ones too.
    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn text(file: &Path) -> String {
        std::fs::read_to_string(file).unwrap()
    }

    #[test]
    fn a_package_changed_after_its_check_leaves_what_was_installed() {
        for (kind, place) in [
            ("locale", "data/ultar/locales/fa"),
            ("native", ""),
            ("data", "data/ultar/apps/fa"),
        ] {
            let t = tempfile::tempdir().unwrap();
            let place = t.path().join("root").join(place);
            std::fs::create_dir_all(place.join("etc")).unwrap();
            std::fs::write(place.join("etc/a"), "old").unwrap();
            // the gzip head stays readable, so files are unpacked before the digest tells
            let long = "x".repeat(200_000);
            let (uap, keys) = package(t.path(), kind, &[("etc/a", "new"), ("etc/b", &long)]);
            let spoil = |bytes: &mut [u8]| {
                // the operating system byte of the gzip header: no unpacker looks at it
                let at = bytes.windows(3).position(|w| w == [0x1f, 0x8b, 8]).unwrap();
                bytes[at + 9] ^= 1;
            };
            assert!(!put_after(t.path(), &uap, &keys, spoil), "{kind}");
            assert_eq!(text(&place.join("etc/a")), "old", "{kind}");
            assert_eq!(names(&place.join("etc")), ["a"], "{kind}");
            let left = names(&t.path().join("root").join(APPS));
            assert!(left.iter().all(|n| !n.starts_with('.')), "{kind}: {left:?}");
            // counter-check: the untouched file goes in
            let (uap, keys) = package(t.path(), kind, &[("etc/a", "new"), ("etc/b", &long)]);
            assert!(put_after(t.path(), &uap, &keys, |_| {}), "{kind}");
            assert_eq!(text(&place.join("etc/a")), "new", "{kind}");
            assert_eq!(names(&place.join("etc")), ["a", "b"], "{kind}");
        }
    }

    #[test]
    fn a_rooted_payload_goes_over_the_system_and_never_through_a_link_out_of_it() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("root");
        std::fs::create_dir_all(root.join("usr/lib")).unwrap();
        std::fs::write(root.join("usr/lib/kept"), "kept").unwrap();
        std::os::unix::fs::symlink("usr/lib", root.join("lib")).unwrap();
        let (uap, keys) = package(t.path(), "native", &[("lib/new", "1"), ("opt/x/y", "2")]);
        assert!(put_after(t.path(), &uap, &keys, |_| {}));
        assert_eq!(names(&root.join("usr/lib")), ["kept", "new"]);
        assert_eq!(text(&root.join("opt/x/y")), "2");
        // a link that leads out of an image that is not running
        std::fs::create_dir(t.path().join("outside")).unwrap();
        std::os::unix::fs::symlink(t.path().join("outside"), root.join("srv")).unwrap();
        let (uap, keys) = package(t.path(), "native", &[("srv/evil", "3")]);
        assert!(!put_after(t.path(), &uap, &keys, |_| {}));
        assert!(names(&t.path().join("outside")).is_empty());
    }

    #[test]
    fn onto_another_file_system_files_are_copied_beside_their_place_first() {
        use std::os::unix::fs::MetadataExt;
        let shm = Path::new("/dev/shm");
        let (Ok(t), Ok(other)) = (tempfile::tempdir(), tempfile::tempdir_in(shm)) else {
            eprintln!("NICHT GEPRÜFT: kein zweites Dateisystem");
            return;
        };
        let device = |p: &Path| std::fs::metadata(p).unwrap().dev();
        if device(t.path()) == device(other.path()) {
            eprintln!("NICHT GEPRÜFT: ein Dateisystem");
            return;
        }
        let (from, to) = (other.path().join("from"), t.path().join("to"));
        std::fs::create_dir_all(from.join("a/b")).unwrap();
        std::fs::write(from.join("a/b/c"), "new").unwrap();
        std::fs::write(from.join("top"), "new").unwrap();
        std::fs::create_dir(&to).unwrap();
        std::fs::write(to.join("top"), "old").unwrap();
        take_over(&from, &to, &to).unwrap();
        assert_eq!(text(&to.join("a/b/c")), "new");
        assert_eq!(text(&to.join("top")), "new");
        assert_eq!(names(&to), ["a", "top"]);
    }
}
