use super::*;

fn w(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn command_line() {
    let base = [
        "--dir", "/d", "--homes", "/home", "--ids", "/i", "--policy", "/p",
    ];
    let a = parse(w(&base), Some("/b".into())).unwrap().unwrap();
    assert_eq!(a.uids, (1000, 19_999));
    let mut more = base.to_vec();
    more.extend(["--uids", "2000-2999", "--allow-root"]);
    more.extend(["--mesh-key", "/m/key.pub", "--mesh-binding", "/r/b"]);
    let a = parse(w(&more), Some("/b".into())).unwrap().unwrap();
    assert_eq!(a.uids, (2000, 2999));
    assert!(a.allow_root);
    assert_eq!(a.mesh_key, Some(PathBuf::from("/m/key.pub")));
    assert_eq!(a.mesh_binding, Some(PathBuf::from("/r/b")));
    assert_eq!(parse(w(&["-h"]), None), Ok(None));
    for bad in [
        &["--uids", "5-1"][..],
        &["--uids", "500-900"],
        &["--uids", "x"],
        &["--zz"],
        &["--dir", "rel"],
        &["--mesh-key", "rel"],
        &["--mesh-binding", "rel"],
    ] {
        let mut v = base.to_vec();
        v.extend_from_slice(bad);
        assert_eq!(parse(w(&v), Some("/b".into())), Err(UsageError), "{bad:?}");
    }
    assert_eq!(parse(w(&base), None), Err(UsageError), "no bus");
    assert!(!StartError::Files.to_string().is_empty());
}
