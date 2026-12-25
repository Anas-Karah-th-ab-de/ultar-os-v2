//! The helper's door (`codewerk.act` on the bus, contract `ultar_bus::messages::codewerk`):
//! one tool with its arguments in, short text out. The tools work only on places the person's
//! documents hold, through [`crate::files`], [`crate::bau`] and [`crate::rebuild`].

use crate::bau::Toolchain;
use crate::place::{Place, APPS};
use crate::{files, project, rebuild};
use std::path::PathBuf;

/// Longest answer in characters (the contract caps bytes; Arabic takes two).
pub const MAX_TEXT_CHARS: usize = 6000;

/// The arguments of one call.
pub struct Args<'a>(pub &'a [(String, String)]);

impl Args<'_> {
    /// The value of `name`, empty when it is not given.
    pub fn get(&self, name: &str) -> &str {
        self.0
            .iter()
            .find(|(k, _)| k == name)
            .map_or("", |(_, v)| v.as_str())
    }
}

fn project_dir(place: &Place, project: &str) -> Result<PathBuf, String> {
    let dir = place.path_of(project).filter(|d| d.is_dir());
    let dir = dir.filter(|d| project::load(d).is_some());
    let in_apps = crate::place::in_documents(project).is_some_and(|p| p.len() == 2 && p[0] == APPS);
    match dir {
        Some(dir) if in_apps => Ok(dir),
        _ => Err(
            "project must be the place code_start told, files://documents/Apps/<folder>".to_owned(),
        ),
    }
}

fn number(text: &str) -> usize {
    text.trim().parse().unwrap_or(1)
}

fn code_tool(place: &Place, tool: &str, a: &Args) -> Result<String, String> {
    if tool == "code_start" {
        let documents = matches!(a.get("documents").trim(), "true" | "yes" | "1");
        let dir = project::start(place, a.get("name"), documents)?;
        let at = place.place_of(&dir).unwrap_or_default();
        return Ok(format!(
            "made the code project {at} from the template: src/lib.rs (logic, plain Rust, tested by code_test) and src/main.rs (window with ultar-ui); change them with code_read/code_edit/code_write, then code_test and code_build"
        ));
    }
    let dir = project_dir(place, a.get("project"))?;
    let rust = Toolchain {
        root: place.rust.clone(),
        cell: place.cell.clone(),
    };
    let data = place.data.clone();
    match tool {
        "code_files" => Ok(files::list(&dir)
            .iter()
            .map(|(f, s)| format!("{f} ({s} bytes)"))
            .collect::<Vec<_>>()
            .join("\n")),
        "code_read" => files::read(&dir, a.get("file"), number(a.get("from"))),
        "code_write" => files::write(&dir, a.get("file"), a.get("text")),
        "code_edit" => files::edit(&dir, a.get("file"), a.get("old"), a.get("new")),
        "code_search" => Ok(files::search(&dir, a.get("text"))),
        "code_test" => rust.test(&dir, &data),
        "code_build" => rust.build(&dir, &data),
        _ => Err("unknown tool".to_owned()),
    }
}

/// Does `tool` with `args`: whether it did what was asked, and what to tell the model.
pub fn act(place: &Place, tool: &str, args: &[(String, String)]) -> (bool, String) {
    let a = Args(args);
    let done = match tool {
        "win_inspect" => {
            rebuild::read_program(place, a.get("file")).map(|(p, _)| rebuild::summary(&p))
        }
        "win_analyze" => rebuild::read_program(place, a.get("file"))
            .map(|(prog, bytes)| crate::analyze::report(&prog, &bytes, a.get("part"))),
        "rebuild_start" => rebuild::start(place, a.get("file"), a.get("name")),
        "rebuild_note" => rebuild::note(place, a.get("order"), a.get("part"), a.get("text")),
        "rebuild_compare" => rebuild::compare(
            place,
            a.get("order"),
            a.get("original"),
            a.get("rebuild"),
            a.get("ignore"),
        ),
        _ => code_tool(place, tool, &a),
    };
    let (ok, text) = match done {
        Ok(text) => (true, text),
        Err(text) => (false, text),
    };
    (ok, text.chars().take(MAX_TEXT_CHARS).collect())
}

#[cfg(feature = "bus")]
/// Answers one request of the service.
pub fn serve(place: &Place, request: ultar_bus::IncomingRequest) {
    use ultar_bus::messages::codewerk::{args_ok, tool_known, Act, Done, ERROR_TOOL};
    use ultar_bus::{Call, ErrorCode};
    if request.method() != Act::METHOD {
        let _ = request.fail(ErrorCode::UnknownMethod);
        return;
    }
    let _ = request.respond(|call: Act| {
        if !tool_known(&call.tool) || !args_ok(&call.args) {
            return Err(ErrorCode::Service(ERROR_TOOL));
        }
        let (ok, text) = act(place, &call.tool, &call.args);
        Ok(Done { ok, text })
    });
}
