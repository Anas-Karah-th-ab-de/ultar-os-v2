//! The helper's door with a stand-in for the office program (`tests/helpers/fake_office.rs`):
//! one call is one run of the program, limited to the areas, read-only unless it may change,
//! ended when the time is over. The real ibisOffice is not part of these tests.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ultar_bus::messages::office::MAX_RESULT;
use ultar_office_suite::agent::{dirs, job, Failure, Refusal};
use ultar_office_suite::run::{list, run, Office};

const FAKE: &str = env!("CARGO_BIN_EXE_ultar-office-fake");

struct Bench {
    root: PathBuf,
    office: Office,
}

impl Bench {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ultar-office-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for area in ["documents", "downloads"] {
            std::fs::create_dir_all(root.join("areas").join(area)).unwrap();
        }
        std::fs::create_dir_all(root.join("outside")).unwrap();
        std::fs::write(
            root.join("areas/documents/a.docx"),
            "Dear Amal, the price is 10.",
        )
        .unwrap();
        std::fs::write(root.join("outside/secret.docx"), "secret").unwrap();
        let log = root.join("runs.log");
        let env = vec![("FAKE_OFFICE_LOG", log.into_os_string())];
        let office = Office::new(PathBuf::from(FAKE), root.join("areas"), env);
        Self { root, office }
    }

    fn areas(&self) -> PathBuf {
        self.root.join("areas")
    }

    fn document(&self) -> String {
        std::fs::read_to_string(self.areas().join("documents/a.docx")).unwrap()
    }

    fn call(&self, change: bool, tool: &str, args: &str, place: &str) -> Result<String, Failure> {
        run(
            &self.office,
            &job(change, tool, args, place, &self.areas()).unwrap(),
        )
    }

    /// The arguments of every run so far.
    fn runs(&self) -> Vec<Vec<String>> {
        let log = std::fs::read_to_string(self.root.join("runs.log")).unwrap_or_default();
        log.lines()
            .map(|l| l.split('\t').map(str::to_owned).collect())
            .collect()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The copies kept in `dir`, oldest first.
fn copies(dir: &Path) -> Vec<String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort();
    let text = |file: &PathBuf| std::fs::read_to_string(file).unwrap();
    files.iter().map(text).collect()
}

const PLACE: &str = "files://documents/a.docx";
const REPLACE: &str = "{\"find\":\"10\",\"replace\":\"12\"}";

#[test]
fn reading_runs_the_program_read_only_and_limited_to_the_areas() {
    let b = Bench::new("read");
    let text = b.call(false, "docx_get_text", "{}", PLACE).unwrap();
    assert_eq!(text, "{\"text\":\"Dear Amal, the price is 10.\"}");
    assert_eq!(
        b.call(false, "app_get_version", "{}", "").unwrap(),
        "{\"name\":\"fake\",\"version\":\"0\"}"
    );
    let runs = b.runs();
    assert_eq!(runs.len(), 2);
    let areas = b.areas();
    let dir = |name: &str| areas.join(name).to_str().unwrap().to_owned();
    for run in &runs {
        assert_eq!(
            *run,
            [
                "--mcp",
                "--read-only",
                "--allow-dir",
                &dir("documents"),
                "--allow-dir",
                &dir("downloads")
            ]
        );
    }
    assert_eq!(b.document(), "Dear Amal, the price is 10.");
}

#[test]
fn a_reading_call_cannot_change_and_a_changing_call_saves_the_document() {
    let b = Bench::new("change");
    // through office.read the program has no changing tool at all
    let refused = b.call(false, "docx_replace_text", REPLACE, PLACE);
    assert_eq!(
        refused,
        Err(Failure::Tool(
            "request_refused: unknown tool docx_replace_text".into()
        ))
    );
    assert_eq!(b.document(), "Dear Amal, the price is 10.");
    // through office.change it is done and saved over the same file
    assert_eq!(
        b.call(true, "docx_replace_text", REPLACE, PLACE).unwrap(),
        "{\"replaced\":1}"
    );
    assert_eq!(b.document(), "Dear Amal, the price is 12.");
    let runs = b.runs();
    assert!(runs[0].contains(&"--read-only".to_owned()));
    assert!(!runs[1].contains(&"--read-only".to_owned()));
    assert!(runs
        .iter()
        .flatten()
        .all(|a| a != "--http" && a != "--call"));
    // a tool that fails changes nothing and its words come back as data
    let failed = b.call(true, "docx_replace_text", "{\"find\":\"x\"}", PLACE);
    assert_eq!(
        failed,
        Err(Failure::Tool(
            "invalid_argument: replace is required".into()
        ))
    );
    assert_eq!(b.document(), "Dear Amal, the price is 12.");
    // saving under another name: the address in `path` is one below the areas
    let copy = "{\"path\":\"files://downloads/copy.docx\"}";
    b.call(true, "app_save_document", copy, PLACE).unwrap();
    assert_eq!(
        std::fs::read_to_string(b.areas().join("downloads/copy.docx")).unwrap(),
        "Dear Amal, the price is 12."
    );
}

/// The program tells which arguments its tools take; for that it gets no folder, and what it
/// tells is the way a caller of the service uses a tool.
#[test]
fn the_program_describes_its_tools_without_reaching_a_document() {
    let b = Bench::new("describe");
    let tools = list(&b.office).unwrap();
    assert_eq!(b.runs(), [["--mcp"]], "one run, no folder");
    let of = |name: &str| tools.iter().find(|t| t.name == name).unwrap();
    // both pages of the list are there: the reading tools and the changing ones
    assert!(!of("docx_get_text").changes && of("docx_replace_text").changes);
    let set: serde_json::Value = serde_json::from_str(&of("xlsx_set_cells").schema).unwrap();
    assert_eq!(
        set["required"],
        serde_json::json!(["sheet", "range", "values"])
    );
    assert!(tools.iter().all(|t| !t.schema.contains("document_id")));
    assert!(of("app_save_document").schema.contains("files://"));
    // a program that is not there or breaks its form gives no list
    let mut broken = Bench::new("describe-broken");
    broken
        .office
        .env
        .push(("FAKE_OFFICE_MODE", "garbage".into()));
    assert_eq!(list(&broken.office), Err(Failure::Program));
}

/// A copy of the document is kept for a change that is saved, not for one the program refused;
/// a file another document is saved over is kept too.
#[test]
fn a_copy_is_kept_only_when_something_is_saved() {
    let mut b = Bench::new("copies");
    let dir = b.root.join("backups");
    b.office.backups = Some(dir.clone());
    for _ in 0..3 {
        let failed = b.call(true, "docx_replace_text", "{\"find\":\"x\"}", PLACE);
        assert!(failed.is_err());
    }
    assert!(copies(&dir).is_empty(), "a change in vain leaves no copy");
    b.call(true, "docx_replace_text", REPLACE, PLACE).unwrap();
    assert_eq!(copies(&dir), ["Dear Amal, the price is 10."]);
    std::fs::write(b.areas().join("downloads/old.docx"), "the old one").unwrap();
    let save = |over: &str| format!("{{\"path\":\"files://downloads/old.docx\"{over}}}");
    let refused = b.call(true, "app_save_document", &save(""), PLACE);
    assert!(refused.is_err() && copies(&dir).len() == 1);
    let over = save(",\"overwrite\":true");
    b.call(true, "app_save_document", &over, PLACE).unwrap();
    assert_eq!(copies(&dir)[1..], ["the old one"]);
}

#[test]
fn nothing_outside_the_areas_is_reached() {
    let b = Bench::new("outside");
    let areas = b.areas();
    for place in [
        "files://documents/../../outside/secret.docx",
        "files://documents",
        "/etc/passwd",
    ] {
        assert_eq!(
            job(false, "docx_get_text", "{}", place, &areas),
            Err(Refusal::Place),
            "{place}"
        );
    }
    let outside = format!(
        "{{\"path\":\"{}\"}}",
        b.root.join("outside/secret.docx").display()
    );
    assert_eq!(
        job(true, "app_save_document", &outside, PLACE, &areas),
        Err(Refusal::Place)
    );
    // a link below the areas that leads outside: not an allowed folder, and the program
    // itself refuses the file behind a link
    std::os::unix::fs::symlink(b.root.join("outside"), areas.join("link")).unwrap();
    std::os::unix::fs::symlink(
        b.root.join("outside/secret.docx"),
        areas.join("documents/s.docx"),
    )
    .unwrap();
    assert_eq!(
        dirs(&areas),
        [areas.join("documents"), areas.join("downloads")]
    );
    for place in ["files://link/secret.docx", "files://documents/s.docx"] {
        let refused = b.call(false, "docx_get_text", "{}", place);
        assert!(
            matches!(&refused, Err(Failure::Tool(e)) if e.starts_with("not_allowed_path")),
            "{place}: {refused:?}"
        );
    }
    assert_eq!(
        b.call(false, "docx_get_text", "{}", "files://documents/none.docx")
            .map_err(|e| matches!(e, Failure::Tool(t) if t.starts_with("file_not_found"))),
        Err(true)
    );
    assert_eq!(
        std::fs::read_to_string(b.root.join("outside/secret.docx")).unwrap(),
        "secret"
    );
}

#[test]
fn a_slow_program_is_ended_and_leaves_nothing_behind() {
    let mut b = Bench::new("slow");
    b.office.time = Duration::from_millis(300);
    let began = Instant::now();
    let slow = b.call(false, "docx_get_text", "{\"fake_sleep_ms\":1500}", PLACE);
    assert_eq!(slow, Err(Failure::Time));
    assert!(
        began.elapsed() < Duration::from_millis(1200),
        "{:?}",
        began.elapsed()
    );
    // the program was ended: what it would have done after its wait never happens
    std::thread::sleep(Duration::from_millis(1800));
    assert!(!Path::new(&b.areas().join("documents/a.late")).exists());
    // a program that never answers at all
    b.office.env.push(("FAKE_OFFICE_MODE", "silent".into()));
    let began = Instant::now();
    assert_eq!(
        b.call(false, "app_get_version", "{}", ""),
        Err(Failure::Time)
    );
    assert!(began.elapsed() < Duration::from_millis(1200));
}

#[test]
fn a_result_that_is_too_large_and_a_program_that_breaks_its_form_are_refused() {
    let mut b = Bench::new("large");
    let big = |bytes: usize| format!("{{\"fake_big\":{bytes}}}");
    assert!(b
        .call(false, "docx_get_text", &big(MAX_RESULT - 64), PLACE)
        .is_ok());
    assert_eq!(
        b.call(false, "docx_get_text", &big(MAX_RESULT + 1), PLACE),
        Err(Failure::Size)
    );
    // far too large: the line is not even read to its end
    assert_eq!(
        b.call(false, "docx_get_text", &big(16 * MAX_RESULT), PLACE),
        Err(Failure::Size)
    );
    for mode in ["garbage", "exit"] {
        b.office.env.push(("FAKE_OFFICE_MODE", mode.into()));
        assert_eq!(
            b.call(false, "app_get_version", "{}", ""),
            Err(Failure::Program),
            "{mode}"
        );
        b.office.env.pop();
    }
    b.office.program = b.root.join("no-such-program");
    assert_eq!(
        b.call(false, "app_get_version", "{}", ""),
        Err(Failure::Program)
    );
}

/// Every tool of the selection the helper is told about has its line in Arabic, English and
/// German (`summary_key`), and the three files hold the same keys.
#[test]
fn every_selected_tool_has_its_summary_in_three_languages() {
    use ultar_bus::messages::office::{tool_list, Kind};
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
    let keys = |lang: &str| -> Vec<String> {
        let text = std::fs::read_to_string(locales.join(format!("{lang}.ftl"))).unwrap();
        let lines = text
            .lines()
            .filter(|l| !l.starts_with('#') && l.contains(" = "));
        lines
            .map(|l| l.split(" = ").next().unwrap().to_owned())
            .collect()
    };
    let (ar, en, de) = (keys("ar"), keys("en"), keys("de"));
    assert_eq!(ar, en);
    assert_eq!(de, en);
    let mut tools = 0;
    for kind in Kind::ALL {
        for tool in tool_list(kind).tools {
            assert!(en.contains(&tool.summary_key), "{}", tool.summary_key);
            tools += 1;
        }
    }
    let summaries = en
        .iter()
        .filter(|k| k.starts_with("app.office-suite.tool."))
        .count();
    assert_eq!(summaries, tools, "no summary without a tool");
}
