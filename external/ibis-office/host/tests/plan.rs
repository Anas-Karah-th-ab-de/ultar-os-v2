use std::path::{Path, PathBuf};
use ultar_office_suite::{locale_of, path_of, plan, Place, Refusal, BRIDGE, MAX_FILES};

fn place() -> Place {
    Place { app: "/app".into(), data: "/data".into(), areas: "/areas".into(), app_id: "office-suite".into(), language: "ar".into() }
}

#[test]
fn an_address_names_a_file_below_the_areas_only() {
    let a = Path::new("/areas");
    assert_eq!(path_of("files://documents/a.docx", a), Some(PathBuf::from("/areas/documents/a.docx")));
    assert_eq!(path_of("files://documents/%D9%85%D8%B3%D8%AA%D9%86%D8%AF.docx", a), Some(PathBuf::from("/areas/documents/مستند.docx")));
    for bad in ["files://documents/../x", "files://documents", "/etc/passwd", "files://documents/a%2Fb", "files://documents/a%", "files://documents/a\n.docx", "file:///etc/passwd", "--export", "files://documents/%00"] {
        assert_eq!(path_of(bad, a), None, "{bad}");
    }
}

#[test]
fn the_start_goes_through_the_bridge_and_the_bundles_own_loader() {
    let start = plan(&place(), &["files://documents/a.xlsx".into()]).unwrap();
    assert_eq!(start.program, PathBuf::from(BRIDGE));
    let args: Vec<String> = start.args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(args, ["--app-id", "office-suite", "--", "/app/assets/lib/ld-linux-x86-64.so.2", "--library-path", "/app/assets/lib", "/app/assets/libexec/ibisOffice", "/areas/documents/a.xlsx"]);
    let env = |name: &str| start.env.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string_lossy().into_owned());
    assert_eq!(env("HOME").as_deref(), Some("/data"));
    assert_eq!(env("XDG_RUNTIME_DIR").as_deref(), Some("/tmp/run"));
    assert_eq!(env("LANG").as_deref(), Some("ar_SY.UTF-8"));
    assert!(env("VK_DRIVER_FILES").unwrap().starts_with("/app/assets/"));
}

#[test]
fn an_argument_that_is_no_address_never_reaches_the_program() {
    // An option of the program (e.g. `--mcp --http`) cannot be passed in through the launcher.
    assert_eq!(plan(&place(), &["--mcp".into()]), Err(Refusal::Address));
    assert_eq!(plan(&place(), &["files://documents/a.docx".into(), "/etc/shadow".into()]), Err(Refusal::Address));
    let many = vec!["files://documents/a.docx".to_owned(); MAX_FILES + 1];
    assert_eq!(plan(&place(), &many), Err(Refusal::TooMany));
    assert_eq!(Refusal::Address.exit_code(), 64);
    assert_eq!(locale_of("xx"), "en_US.UTF-8");
}
