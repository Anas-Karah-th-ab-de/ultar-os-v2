use std::path::{Path, PathBuf};
use ultar_office_suite::{locale_of, path_of, plan, Place, Refusal, MAX_FILES};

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
fn the_start_is_the_program_itself_with_the_files_as_paths() {
    let start = plan(&place(), &["files://documents/a.xlsx".into()]).unwrap();
    assert_eq!(start.program, PathBuf::from("/app/assets/runtime/lib/ld-linux-x86-64.so.2"));
    let args: Vec<String> = start.args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(args, ["--library-path", "/app/assets/runtime/lib", "/app/assets/libexec/ibisOffice", "/areas/documents/a.xlsx"]);
    assert_eq!(start.lead, 3);
    let env = |name: &str| start.env.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string_lossy().into_owned());
    assert_eq!(env("HOME").as_deref(), Some("/data"));
    assert_eq!(env("LANG").as_deref(), Some("ar_SY.UTF-8"));
    assert!(env("WAYLAND_DISPLAY").is_none() && env("DISPLAY").is_none());
    assert_eq!(env("ULTAR_OFFICE_PICK").as_deref(), Some("/app/ultar-office-pick"));
    assert_eq!(env("FONTCONFIG_FILE").as_deref(), Some("/app/assets/fonts/fonts.conf"));
    assert!(env("VK_DRIVER_FILES").unwrap().split(':').all(|f| f.starts_with("/app/assets/runtime/icd/")));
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

#[test]
fn the_launchers_address_is_opened_and_a_place_in_the_document_is_dropped() {
    use ultar_office_suite::{path_of, requests};
    let asked = requests(
        Some("files://documents/a.docx#b12".to_owned()),
        ["files://documents/a.docx#b12".to_owned(), String::new(), "files://documents/b.xlsx".to_owned()],
    );
    assert_eq!(asked, ["files://documents/a.docx#b12", "files://documents/b.xlsx"]);
    let start = plan(&place(), &asked).unwrap();
    let n = start.args.len();
    assert_eq!(start.args[n - 2].to_str(), Some("/areas/documents/a.docx"));
    assert_eq!(start.args[n - 1].to_str(), Some("/areas/documents/b.xlsx"));
    assert_eq!(path_of("files://documents/a%23b.docx", "/areas".as_ref()).unwrap().to_str(), Some("/areas/documents/a#b.docx"));
    assert!(requests(None, Vec::<String>::new()).is_empty());
}
