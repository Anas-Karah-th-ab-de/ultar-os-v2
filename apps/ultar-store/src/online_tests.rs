use super::*;
use crate::source::{sign_catalog, EmbeddedCatalogSource};
use ed25519_dalek::SigningKey;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// A server double: name → body; `down` simulates no connection.
#[derive(Default)]
struct FakeServer {
    files: Mutex<HashMap<String, Vec<u8>>>,
    down: AtomicBool,
}

struct FakeFetch(Arc<FakeServer>);

impl Fetch for FakeFetch {
    fn get(&self, url: &str, max: u64, sink: &mut dyn Write) -> Result<u64, FetchError> {
        if self.0.down.load(Ordering::SeqCst) {
            return Err(FetchError::Unreachable);
        }
        let name = url.rsplit('/').next().unwrap_or_default();
        let files = self.0.files.lock().unwrap();
        let body = files.get(name).ok_or(FetchError::Status(404))?;
        if body.len() as u64 > max {
            return Err(FetchError::TooLarge);
        }
        // in blocks, as a network delivers it (the progress tests count them)
        for block in body.chunks(5) {
            sink.write_all(block).map_err(|_| FetchError::Io)?;
        }
        Ok(body.len() as u64)
    }

    fn get_from(
        &self,
        url: &str,
        from: u64,
        max: u64,
        sink: &mut dyn Write,
    ) -> Result<u64, FetchError> {
        if self.0.down.load(Ordering::SeqCst) {
            return Err(FetchError::Unreachable);
        }
        let name = url.rsplit('/').next().unwrap_or_default();
        let files = self.0.files.lock().unwrap();
        let body = files.get(name).ok_or(FetchError::Status(404))?;
        let rest = body.get(from as usize..).ok_or(FetchError::Status(416))?;
        if rest.len() as u64 > max {
            return Err(FetchError::TooLarge);
        }
        sink.write_all(rest).map_err(|_| FetchError::Io)?;
        Ok(rest.len() as u64)
    }
}

struct Setup {
    _dir: tempfile::TempDir,
    server: Arc<FakeServer>,
    source: OnlineCatalogSource,
    cache: PathBuf,
    shared: PathBuf,
    key: SigningKey,
}

fn catalog_body(pkg_sha: &str, size: usize) -> String {
    format!(
        "format_version = 1\n\n[[app]]\nid = \"km-code-craft.appbuilder\"\ncategory = \"developer\"\nicon = \"code\"\npublisher = \"KM Code Craft\"\nsource = \"ultar\"\nversion = \"0.8.0\"\nsize_download = {size}\npackage = \"appbuilder-0.8.0.uap\"\nsha256 = \"{pkg_sha}\"\n[app.name]\nar = \"باني التطبيقات\"\nen = \"App Builder\"\n[app.summary]\nar = \"s\"\nen = \"s\"\n[app.description]\nar = \"d\"\nen = \"d\"\n"
    )
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let keys = dir.path().join("keys");
    std::fs::create_dir_all(&keys).unwrap();
    let key = SigningKey::from_bytes(&[4u8; 32]);
    std::fs::write(
        keys.join("km-code-craft.ed25519"),
        hex::encode(key.verifying_key().to_bytes()) + "\n",
    )
    .unwrap();
    let server = Arc::new(FakeServer::default());
    let pkg = b"signed package bytes".to_vec();
    let body = catalog_body(&hex::encode(Sha256::digest(&pkg)), pkg.len());
    publish(&server, &key, &body);
    server
        .files
        .lock()
        .unwrap()
        .insert("appbuilder-0.8.0.uap".into(), pkg);
    let cache = dir.path().join("cache");
    let shared = dir.path().join("shared");
    let fallback: Arc<dyn CatalogSource> =
        Arc::new(EmbeddedCatalogSource::new("image", crate::SAMPLE_CATALOG));
    let source = OnlineCatalogSource::new(
        "https://store.example/store/v1/",
        &cache,
        &keys,
        Box::new(FakeFetch(Arc::clone(&server))),
        fallback,
    )
    .unwrap()
    .with_shared_cache(&shared);
    Setup {
        _dir: dir,
        server,
        source,
        cache,
        shared,
        key,
    }
}

fn publish(server: &FakeServer, key: &SigningKey, body: &str) {
    let mut files = server.files.lock().unwrap();
    files.insert(CATALOG_FILE.into(), body.as_bytes().to_vec());
    files.insert(
        format!("{CATALOG_FILE}.sig"),
        sign_catalog(body.as_bytes(), key).into_bytes(),
    );
}

#[test]
fn loads_verifies_caches_and_downloads_a_pinned_package() {
    let s = setup();
    assert_eq!(s.source.name(), "store.example");
    let loaded = s.source.load().unwrap();
    assert!(loaded.verified);
    assert_eq!(loaded.catalog.apps.len(), 1);
    assert_eq!(
        loaded.dir.as_deref(),
        Some(s.cache.display().to_string().as_str())
    );
    assert!(s.cache.join(CATALOG_FILE).is_file());
    let pkg = s.cache.join("appbuilder-0.8.0.uap");
    s.source
        .ensure_package(&pkg, &mut PackageWatch::default())
        .unwrap();
    assert_eq!(std::fs::read(&pkg).unwrap(), b"signed package bytes");
    // Present and matching: no second download (server down does not matter).
    s.server.down.store(true, Ordering::SeqCst);
    s.source
        .ensure_package(&pkg, &mut PackageWatch::default())
        .unwrap();
}

#[test]
fn publishes_the_verified_cache_the_shell_can_read() {
    let s = setup();
    s.source.load().unwrap();
    // The shared cache holds the body and its signature, and verifies against the trusted
    // keys exactly as the shell's overview search reads it (model/store.rs).
    assert!(s.shared.join(CATALOG_FILE).is_file());
    let keys = s._dir.path().join("keys");
    let loaded = FileCatalogSource::new(&s.shared, &keys).load().unwrap();
    assert!(loaded.verified);
    assert_eq!(loaded.catalog.apps[0].id, "km-code-craft.appbuilder");
}

#[test]
fn offline_uses_the_verified_cache_then_the_image_catalogue() {
    let s = setup();
    s.source.load().unwrap();
    assert!(s.source.reached());
    s.server.down.store(true, Ordering::SeqCst);
    let cached = s.source.load().unwrap();
    assert_eq!(cached.catalog.apps[0].id, "km-code-craft.appbuilder");
    assert!(
        !s.source.reached(),
        "a copy, and the page of a missing app says so"
    );
    // A cache damaged on disk is verified again and refused → image catalogue.
    std::fs::write(s.cache.join(CATALOG_FILE), "format_version = 1\n").unwrap();
    let image = s.source.load().unwrap();
    assert_eq!(image.catalog.apps.len(), 9);
    assert_eq!(image.dir, None);
    assert!(!s.source.reached());
    s.server.down.store(false, Ordering::SeqCst);
    s.source.load().unwrap();
    assert!(s.source.reached());
}

#[test]
fn tampered_or_unsigned_server_catalogue_is_refused_and_not_cached() {
    let s = setup();
    let other = SigningKey::from_bytes(&[5u8; 32]);
    publish(&s.server, &other, &catalog_body(&"0".repeat(64), 1));
    assert_eq!(s.source.load(), Err(SourceError::UnknownSigner));
    assert!(!s.cache.join(CATALOG_FILE).exists());
    // Body changed after signing.
    publish(&s.server, &s.key, &catalog_body(&"0".repeat(64), 1));
    s.server
        .files
        .lock()
        .unwrap()
        .insert(CATALOG_FILE.into(), b"format_version = 1\n".to_vec());
    assert_eq!(s.source.load(), Err(SourceError::UnknownSigner));
    // No signature on the server.
    s.server
        .files
        .lock()
        .unwrap()
        .remove(&format!("{CATALOG_FILE}.sig"));
    assert_eq!(s.source.load(), Err(SourceError::Unsigned));
}

#[test]
fn package_must_match_the_pinned_digest_and_size() {
    let s = setup();
    s.source.load().unwrap();
    s.server.files.lock().unwrap().insert(
        "appbuilder-0.8.0.uap".into(),
        b"evil package bytes!!".to_vec(),
    );
    let pkg = s.cache.join("appbuilder-0.8.0.uap");
    assert_eq!(
        s.source.ensure_package(&pkg, &mut PackageWatch::default()),
        Err(SourceError::PackageMismatch)
    );
    assert!(!pkg.exists());
    assert!(!s.cache.join("appbuilder-0.8.0.uap.part").exists());
    // Larger than the signed size.
    s.server
        .files
        .lock()
        .unwrap()
        .insert("appbuilder-0.8.0.uap".into(), vec![0u8; 4096]);
    assert_eq!(
        s.source.ensure_package(&pkg, &mut PackageWatch::default()),
        Err(SourceError::PackageMismatch)
    );
    // A package that is not in the verified catalogue is never fetched.
    assert_eq!(
        s.source
            .ensure_package(&s.cache.join("other.uap"), &mut PackageWatch::default()),
        Err(SourceError::Unreadable)
    );
    // Offline download: unreachable.
    s.server.down.store(true, Ordering::SeqCst);
    assert_eq!(
        s.source.ensure_package(&pkg, &mut PackageWatch::default()),
        Err(SourceError::Unreadable)
    );
}

/// A loaded catalogue naming the 20-byte package, and the package's path.
fn with_package(s: &Setup, sized: bool) -> PathBuf {
    let pkg = b"signed package bytes";
    let mut body = catalog_body(&hex::encode(Sha256::digest(pkg)), pkg.len());
    if !sized {
        body = body.replace("size_download = 20\n", "");
    }
    publish(&s.server, &s.key, &body);
    let name = "appbuilder-0.8.0.uap";
    s.server
        .files
        .lock()
        .unwrap()
        .insert(name.into(), pkg.to_vec());
    s.source.load().unwrap();
    s.cache.join(name)
}

#[test]
fn download_reports_the_loaded_share_of_the_signed_size() {
    let s = setup();
    let pkg = with_package(&s, true);
    let mut seen = Vec::new();
    let mut note = |share: f32| seen.push((share * 100.0).round() as u32);
    let mut watch = PackageWatch {
        progress: Some(&mut note),
        ..PackageWatch::default()
    };
    s.source.ensure_package(&pkg, &mut watch).unwrap();
    assert!(!watch.disk_full);
    assert_eq!(seen, [25, 50, 75, 100]);
    // Already there and matching: nothing is loaded, so nothing is reported.
    let mut again = Vec::new();
    let mut note = |share: f32| again.push(share);
    let mut watch = PackageWatch {
        progress: Some(&mut note),
        ..PackageWatch::default()
    };
    s.source.ensure_package(&pkg, &mut watch).unwrap();
    assert!(again.is_empty());
}

#[test]
fn download_without_a_signed_size_reports_no_number() {
    let s = setup();
    let pkg = with_package(&s, false);
    let mut seen = Vec::new();
    let mut note = |share: f32| seen.push(share);
    let mut watch = PackageWatch {
        progress: Some(&mut note),
        ..PackageWatch::default()
    };
    s.source.ensure_package(&pkg, &mut watch).unwrap();
    assert!(seen.is_empty(), "a share without a total would be a guess");
    assert!(pkg.is_file());
}

#[test]
fn cancelled_download_leaves_no_file_behind() {
    let s = setup();
    let pkg = with_package(&s, true);
    let cancel = AtomicBool::new(false);
    let mut seen = Vec::new();
    let mut note = |share: f32| {
        seen.push((share * 100.0).round() as u32);
        if share >= 0.5 {
            cancel.store(true, Ordering::SeqCst);
        }
    };
    let mut watch = PackageWatch {
        cancel: Some(&cancel),
        progress: Some(&mut note),
        disk_full: false,
    };
    assert!(s.source.ensure_package(&pkg, &mut watch).is_err());
    assert!(watch.cancelled() && !watch.disk_full);
    assert_eq!(seen, [25, 50], "nothing is loaded after the cancel");
    assert!(!pkg.exists());
    assert!(!s.cache.join("appbuilder-0.8.0.uap.part").exists());
    // The next try starts clean and finishes.
    cancel.store(false, Ordering::SeqCst);
    s.source
        .ensure_package(&pkg, &mut PackageWatch::default())
        .unwrap();
    assert_eq!(std::fs::read(&pkg).unwrap(), b"signed package bytes");
}

#[test]
fn unpinned_online_package_is_refused() {
    let s = setup();
    let body =
        catalog_body(&"0".repeat(64), 1).replace(&format!("sha256 = \"{}\"\n", "0".repeat(64)), "");
    publish(&s.server, &s.key, &body);
    s.source.load().unwrap();
    assert_eq!(
        s.source.ensure_package(
            &s.cache.join("appbuilder-0.8.0.uap"),
            &mut PackageWatch::default()
        ),
        Err(SourceError::PackageMismatch)
    );
}

#[test]
fn only_https_base_urls() {
    assert!(valid_base_url(DEFAULT_URL));
    for bad in ["http://x", "ftp://x", "https://a b", "https://x\n", ""] {
        assert!(!valid_base_url(bad), "{bad}");
    }
    let fallback: Arc<dyn CatalogSource> =
        Arc::new(EmbeddedCatalogSource::new("image", crate::SAMPLE_CATALOG));
    let server = Arc::new(FakeServer::default());
    assert!(OnlineCatalogSource::new(
        "http://plain.example",
        "/tmp/x",
        "/tmp/y",
        Box::new(FakeFetch(server)),
        fallback
    )
    .is_err());
}

#[test]
fn fuzzed_server_answers_never_panic_and_never_verify() {
    let s = setup();
    let mut x: u64 = 0x1234_5678_9abc_def0;
    for round in 0..300 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let len = (x % 300) as usize;
        let junk: Vec<u8> = (0..len)
            .map(|i| (x.rotate_left(i as u32 % 64) & 0xff) as u8)
            .collect();
        {
            let mut files = s.server.files.lock().unwrap();
            if round % 2 == 0 {
                files.insert(CATALOG_FILE.into(), junk);
            } else {
                files.insert(format!("{CATALOG_FILE}.sig"), junk);
            }
        }
        if let Ok(loaded) = s.source.load() {
            // Only the genuine catalogue or a verified fallback can load.
            assert!(loaded.verified);
        }
    }
}

#[test]
fn a_components_files_are_served_from_any_byte_and_nothing_else_is() {
    let s = setup();
    let (uap, archive) = (
        "foreign.linux-runtime-26.04-1-amd64.uap",
        "foreign.linux-runtime-26.04-1-amd64.tar.gz",
    );
    let hash = "ab".repeat(32);
    let body = format!(
        "{}[[component]]\nid = \"foreign.linux-programs\"\ncategory = \"linux\"\n\
         source = \"linux\"\nicon = \"package\"\npublisher = \"KM Code Craft\"\n\
         version = \"26.04-1\"\narch = \"x86_64\"\npackage = \"{uap}\"\nsize_download = 3\n\
         sha256 = \"{hash}\"\narchive = \"{archive}\"\nsize_archive = 10\n\
         sha256_archive = \"{hash}\"\n[component.name]\nar = \"a\"\nen = \"Linux programs\"\n\
         [component.summary]\nar = \"s\"\nen = \"s\"\n[component.description]\nar = \"d\"\nen = \"d\"\n",
        catalog_body(&hash, 1)
    );
    {
        let mut files = s.server.files.lock().unwrap();
        files.insert(archive.into(), b"0123456789".to_vec());
        files.insert("secret.tar.gz".into(), b"not for the store".to_vec());
    }
    let read = |name: &str, from: u64, max: u64| {
        let mut out = Vec::new();
        CatalogSource::read_file(&s.source, name, from, max, &mut out).map(|n| (n, out))
    };
    // before a verified catalogue names it, nothing is fetched
    assert_eq!(read(archive, 0, 10), Err(FetchError::Status(404)));
    publish(&s.server, &s.key, &body);
    assert_eq!(s.source.load().unwrap().catalog.components.len(), 1);
    assert_eq!(read(archive, 0, 10), Ok((10, b"0123456789".to_vec())));
    // continuing a download that broke off
    assert_eq!(read(archive, 6, 4), Ok((4, b"6789".to_vec())));
    // never more than asked
    assert_eq!(read(archive, 0, 9), Err(FetchError::TooLarge));
    // a file the catalogue does not name stays on the server, whatever it is called
    assert_eq!(read("secret.tar.gz", 0, 100), Err(FetchError::Status(404)));
    assert_eq!(
        read("appbuilder-0.8.0.uap", 0, 100),
        Err(FetchError::Status(404))
    );
    s.server.down.store(true, Ordering::SeqCst);
    assert_eq!(read(archive, 0, 10), Err(FetchError::Unreachable));
}

/// B-06: the server's list of revoked keys reaches the publish directory as it is (the
/// launcher verifies it); without one nothing is written.
#[test]
fn the_list_of_revoked_keys_is_published_for_the_launcher() {
    let s = setup();
    s.source.load().unwrap();
    assert!(!s.shared.join("ultar-revoked.list").exists());
    {
        let mut files = s.server.files.lock().unwrap();
        files.insert(
            "ultar-revoked.list".into(),
            b"ultar-revoked 1\nserial=1\n".to_vec(),
        );
        files.insert("ultar-revoked.list.sig".into(), b"id\nsig".to_vec());
    }
    s.source.load().unwrap();
    assert_eq!(
        std::fs::read(s.shared.join("ultar-revoked.list")).unwrap(),
        b"ultar-revoked 1\nserial=1\n"
    );
    assert_eq!(
        std::fs::read(s.shared.join("ultar-revoked.list.sig")).unwrap(),
        b"id\nsig"
    );
}
