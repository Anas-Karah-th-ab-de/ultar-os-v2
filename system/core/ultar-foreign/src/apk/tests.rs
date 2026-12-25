//! The APK readers against real and broken files.

use super::*;

fn report() -> Report {
    Report {
        package: "org.example.calc".into(),
        label: "Calculator".into(),
        labels: vec![("ar".into(), "آلة حاسبة".into())],
        version: "1.4.2".into(),
        version_code: 42,
        min_sdk: 21,
        activity: "org/example/calc/Main".into(),
        abi: Abi::Java,
        sig: Sig::Valid(2),
        signers: vec![("ab".repeat(32), "Jane".into())],
        permissions: vec!["android.permission.INTERNET".into()],
        icon: Some(b"\x89PNG\r\n\x1a\nrest".to_vec()),
    }
}

#[test]
fn a_report_survives_its_lines_and_odd_answers_are_refused() {
    let r = report();
    assert_eq!(Report::from_lines(&r.to_lines()), Some(r.clone()));
    let lines = r.to_lines();
    for (from, to) in [
        ("package=org.example.calc", "package=../etc"),
        ("activity=org/example/calc/Main", "activity=../../x"),
        ("sig=v2", "sig=v9"),
        ("\nend\n", "\n"),
        ("abi=java", "abi=sparc"),
        ("code=42", "code=x"),
    ] {
        assert!(
            Report::from_lines(&lines.replacen(from, to, 1)).is_none(),
            "{to}"
        );
    }
    let unsigned = lines.replacen("sig=v2", "sig=none", 1);
    assert!(
        Report::from_lines(&unsigned).is_none(),
        "signers without a signature"
    );
}

#[test]
fn refusals_follow_processor_and_signature() {
    use ultar_bus::messages::foreign::Refusal as R;
    let mut r = report();
    assert_eq!(r.refusal(), None);
    r.abi = Abi::Arm;
    assert_eq!(r.refusal(), Some(R::NeedsArm));
    r.abi = Abi::Native;
    r.sig = Sig::OldOnly;
    assert_eq!(r.refusal(), Some(R::OldSignature));
    r.sig = Sig::Valid(3);
    r.activity.clear();
    assert_eq!(r.refusal(), Some(R::NoStartScreen));
}

#[test]
fn names_and_libraries() {
    assert!(package_ok("org.happysanta.gd"));
    for bad in ["org", "org..x", "1org.x", "org.x/y", "org.x-y", ""] {
        assert!(!package_ok(bad), "{bad}");
    }
    assert_eq!(lib_name("lib/x86_64/libgame.so"), Some("libgame.so"));
    for bad in [
        "lib/arm64-v8a/libx.so",
        "lib/x86_64/../x.so",
        "lib/x86_64/a/b.so",
        "lib/x86_64/.so",
        "lib/x86_64/x.txt",
    ] {
        assert_eq!(lib_name(bad), None, "{bad}");
    }
    let names = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(abi_of(&names(&["classes.dex"])), Abi::Java);
    assert_eq!(
        abi_of(&names(&["lib/arm64-v8a/a.so", "lib/x86_64/a.so"])),
        Abi::Native
    );
    assert_eq!(
        abi_of(&names(&["lib/arm64-v8a/a.so", "lib/armeabi-v7a/a.so"])),
        Abi::Arm
    );
    assert_eq!(abi_of(&names(&["lib/x86/a.so"])), Abi::Other);
    // an ARM machine (the phone): its own 64-bit code runs, x86 code and 32-bit ARM code do not
    let arm = |l: &[&str]| abi_on(&names(l), "arm64-v8a");
    assert_eq!(arm(&["classes.dex"]), Abi::Java);
    assert_eq!(arm(&["lib/arm64-v8a/a.so", "lib/x86_64/a.so"]), Abi::Native);
    assert_eq!(arm(&["lib/x86_64/a.so"]), Abi::Other);
    assert_eq!(arm(&["lib/armeabi-v7a/a.so"]), Abi::Other);
}

#[test]
fn base64_round_trips() {
    for n in 0..20 {
        let data: Vec<u8> = (0..n).map(|i| (i * 37) as u8).collect();
        assert_eq!(unbase64(&base64(&data)), Some(data));
    }
    assert_eq!(unbase64("abc"), None);
    assert_eq!(unbase64("a=bc"), None);
}

/// A small unsigned app with one native library.
fn sample_apk(big_icon: &[u8]) -> Vec<u8> {
    use crate::apk::zip::tests::build;
    let manifest = axml::tests::sample();
    let table = arsc::tests::sample(
        "Calculator",
        "آلة حاسبة",
        &[
            (240, "res/mipmap-hdpi/ic.png"),
            (640, "res/mipmap-xxxhdpi/ic.png"),
        ],
    );
    build(
        &[
            ("AndroidManifest.xml", &manifest),
            ("resources.arsc", &table),
            ("res/mipmap-hdpi/ic.png", b"\x89PNG\r\n\x1a\nsmall"),
            ("res/mipmap-xxxhdpi/ic.png", big_icon),
            ("lib/x86_64/libx.so", b"\x7fELF"),
            ("classes.dex", b"dex"),
        ],
        true,
    )
}

#[test]
fn a_whole_apk_is_read() {
    let big_icon = b"\x89PNG\r\n\x1a\nbig".to_vec();
    let apk = sample_apk(&big_icon);
    let path = std::env::temp_dir().join(format!("apk-{}.apk", std::process::id()));
    std::fs::write(&path, &apk).unwrap();
    let r = analyze(std::fs::File::open(&path).unwrap()).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(r.package, "org.example.calc");
    assert_eq!(r.label, "Calculator");
    assert_eq!(r.labels, vec![("ar".to_owned(), "آلة حاسبة".to_owned())]);
    assert_eq!(r.version, "1.4.2");
    assert_eq!(r.activity, "org/example/calc/Main");
    assert_eq!(r.abi, Abi::Native);
    assert_eq!(r.sig, Sig::Unsigned);
    assert_eq!(r.icon, Some(big_icon));
    assert_eq!(
        r.refusal(),
        Some(ultar_bus::messages::foreign::Refusal::Unsigned)
    );
    assert_eq!(Report::from_lines(&r.to_lines()), Some(r));
    // signed: nothing refused, the signer is known
    let signed = crate::apk::testsign::resign(&apk, "Ultar Test A").unwrap();
    std::fs::write(&path, &signed).unwrap();
    let r = analyze(std::fs::File::open(&path).unwrap()).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(r.sig, Sig::Valid(2));
    assert_eq!(r.refusal(), None);
    assert_eq!(r.signers.len(), 1);
    assert_eq!(r.signers[0].1, "Ultar Test A");
    assert_eq!(Report::from_lines(&r.to_lines()), Some(r));
}

/// The service's umask is 077, and the app runs as a user of its own: what it needs of the
/// area is readable for everybody, also its native libraries and an `apps` made just now.
#[test]
fn a_placed_app_is_readable_for_its_own_user_whatever_the_umask() {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("apk-place-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("in.apk");
    let signed = crate::apk::testsign::resign(&sample_apk(b"png"), "Ultar Test A").unwrap();
    std::fs::write(&file, signed).unwrap();
    let apps = root.join("apps");
    let old = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    let code = place_in(&apps, &file, "org.example.calc");
    rustix::process::umask(old);
    assert_eq!(code, 0);
    let mode = |p: &str| {
        let m = std::fs::metadata(apps.join(p)).unwrap().permissions();
        m.mode() & 0o7777
    };
    for folder in ["", "org.example.calc", "org.example.calc/lib"] {
        assert_eq!(mode(folder), 0o755, "{folder}");
    }
    assert_eq!(mode("org.example.calc/base.apk"), 0o644);
    assert_eq!(mode("org.example.calc/lib/libx.so"), 0o644);
    // another package's name: refused, nothing put there
    assert_eq!(place_in(&apps, &file, "org.example.other"), 5);
    assert!(!apps.join("org.example.other").exists());
    let _ = std::fs::remove_dir_all(&root);
}
