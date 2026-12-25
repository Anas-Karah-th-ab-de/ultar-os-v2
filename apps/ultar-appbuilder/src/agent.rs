//! The helper's door (`appbuilder` on the bus, contract
//! `ultar_bus::messages::appbuilder`): the agent actions of the manifest – `check_project`,
//! `build_package`, `install_package` – done by the same code as the window's buttons
//! ([`crate::project`], [`crate::devkey`], [`crate::package`]). The program
//! `ultar-appbuilder-agent` runs it in the app's cell; it hands out what the action makes (the
//! findings, the package's place, the key id) and nothing of the app's data area – the
//! developer key stays there (APP-RULES §9).
//!
//! A project or package is named as `files://documents/<path>` and found below the areas the
//! cell binds. Nothing in a project may be a link: a link could make the package carry a
//! file from elsewhere (the developer key) or put the package elsewhere.

use crate::error::{AppError, Issue};
use crate::{devkey, kit, package, project};
use std::path::{Path, PathBuf};
use ultar_appkit::{change, templates};
use ultar_bus::messages::appbuilder::{
    in_documents, package_ok, project_ok, sheet_ok, AppChanged, AppShown, AppStarted, AppTemplates,
    BuildPackage, ChangeApp, CheckProject, InstallPackage, PackageBuilt, PackageInstalled,
    ProjectReport, ShowApp, StartApp, TemplateList, AREA, ERROR_KEY, ERROR_LAUNCHER,
    ERROR_NAME_TAKEN, ERROR_PACK, ERROR_PLACE, ERROR_PLAN, ERROR_REFUSED, ERROR_RUNTIME,
    ERROR_TEMPLATE, MAX_ISSUES, MAX_NAME, MAX_STEPS_TEXT,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest};

/// Most entries of a project looked at for links.
const MAX_ENTRIES: usize = 20_000;
/// Deepest folder of a project looked at.
const MAX_DEPTH: usize = 32;

/// Where the service finds the person's documents and its own data in the cell.
#[derive(Debug, Clone)]
pub struct Place {
    /// Where the cell binds the person's areas (`ULTAR_AREAS`, `/areas`).
    pub areas: PathBuf,
    /// The app's data area with the developer key (`ULTAR_APP_DATA`, `/data`).
    pub data: PathBuf,
    /// The kit's runtime that apps from templates run (`ULTAR_APPKIT_RUNTIME`, by default
    /// `/app/ultar-appkit-run` – in the App-Builder's own package).
    pub runtime: PathBuf,
}

/// Hands a built package to the launcher (the bus in the program, a double in tests).
pub type Installer<'a> = &'a dyn Fn(&Path) -> Result<String, AppError>;

fn encode(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    for b in part.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl Place {
    /// The documents folder in the cell.
    fn documents(&self) -> PathBuf {
        self.areas.join(AREA)
    }

    /// The path `place` names, when nothing on the way from the documents is a link.
    fn path_of(&self, place: &str) -> Option<PathBuf> {
        let mut path = self.documents();
        for part in in_documents(place)? {
            path.push(part);
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if meta.file_type().is_symlink() {
                return None;
            }
        }
        Some(path)
    }

    /// The `files://documents/…` place of `path` (a path below the documents).
    fn place_of(&self, path: &Path) -> Option<String> {
        let rest = path.strip_prefix(self.documents()).ok()?;
        let parts: Option<Vec<String>> = rest
            .components()
            .map(|c| c.as_os_str().to_str().map(encode))
            .collect();
        Some(format!("files://{AREA}/{}", parts?.join("/")))
    }
}

/// Whether a link lies anywhere in the project folder `dir` (or it is too large to tell).
fn has_links(dir: &Path) -> bool {
    let mut open = vec![(dir.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((folder, depth)) = open.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            return true;
        };
        for entry in entries {
            seen += 1;
            let Ok(kind) = entry.and_then(|e| Ok((e.path(), e.file_type()?))) else {
                return true;
            };
            if kind.1.is_symlink() || seen > MAX_ENTRIES {
                return true;
            }
            if kind.1.is_dir() {
                if depth >= MAX_DEPTH {
                    return true;
                }
                open.push((kind.0, depth + 1));
            }
        }
    }
    false
}

/// The findings as short words (`no-manifest`, `missing-section form`).
fn words(issues: &[Issue]) -> Vec<String> {
    let word = |issue: &Issue| {
        let key = issue.message_key();
        let word = key.rsplit('.').next().unwrap_or(key);
        match issue {
            Issue::MissingSection(section) => format!("{word} {section}"),
            _ => word.to_owned(),
        }
    };
    issues.iter().take(MAX_ISSUES).map(word).collect()
}

/// The project folder `place` names, without links; `Err(ERROR_PLACE)` otherwise.
fn project_dir(place: &Place, project: &str) -> Result<PathBuf, u32> {
    let dir = project_ok(project)
        .then(|| place.path_of(project))
        .flatten()
        .filter(|dir| dir.is_dir() && !has_links(dir));
    dir.ok_or(ERROR_PLACE)
}

/// `check_project`: what the check of the project finds.
pub fn check(place: &Place, project: &str) -> Result<ProjectReport, u32> {
    let dir = project_dir(place, project)?;
    Ok(match project::check(&dir) {
        Ok(checked) => ProjectReport {
            id: checked.id,
            version: checked.version,
            issues: Vec::new(),
        },
        Err(issues) => ProjectReport {
            issues: words(&issues),
            ..ProjectReport::default()
        },
    })
}

/// `build_package`: checks, packs, signs and verifies; the package's place and the key id.
pub fn build(place: &Place, project: &str) -> Result<PackageBuilt, u32> {
    let dir = project_dir(place, project)?;
    let checked = match project::check(&dir) {
        Ok(checked) => checked,
        Err(issues) => {
            return Ok(PackageBuilt {
                issues: words(&issues),
                ..PackageBuilt::default()
            })
        }
    };
    let key = devkey::load_or_create(&place.data).map_err(|_| ERROR_KEY)?;
    let path = package::build(&checked, &key).map_err(|_| ERROR_PACK)?;
    Ok(PackageBuilt {
        package: place.place_of(&path).ok_or(ERROR_PACK)?,
        key: key.id,
        issues: Vec::new(),
    })
}

/// `install_package`: hands the package to the launcher, which checks its signature again.
pub fn install(
    place: &Place,
    package: &str,
    installer: Installer,
) -> Result<PackageInstalled, u32> {
    let path = package_ok(package)
        .then(|| place.path_of(package))
        .flatten()
        .filter(|p| p.is_file())
        .ok_or(ERROR_PLACE)?;
    match installer(&path) {
        Ok(app) => Ok(PackageInstalled { app }),
        Err(AppError::NoLauncher) => Err(ERROR_LAUNCHER),
        Err(AppError::NameTaken { .. }) => Err(ERROR_NAME_TAKEN),
        Err(_) => Err(ERROR_REFUSED),
    }
}

/// `app_templates`: the templates and the parts of the kit.
pub fn app_templates() -> TemplateList {
    TemplateList {
        templates: templates::describe(),
        parts: ultar_appkit::parts::describe(),
    }
}

fn name_ok(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && name.chars().count() <= MAX_NAME && !name.chars().any(char::is_control)
}

/// `app_start`: a new project from a template or a sheet, in the language of the session.
pub fn app_start(
    place: &Place,
    call: &StartApp,
    lang: ultar_i18n::Lang,
) -> Result<AppStarted, u32> {
    if !name_ok(&call.name) {
        return Err(ERROR_TEMPLATE);
    }
    let (plan, rows, fallback) = if call.sheet.is_empty() {
        let tr = ultar_appkit::i18n::translator(lang);
        let plan = templates::make(&call.template, &call.name, &tr).ok_or(ERROR_TEMPLATE)?;
        (plan, Vec::new(), call.template.clone())
    } else {
        let path = sheet_ok(&call.sheet)
            .then(|| place.path_of(&call.sheet))
            .flatten()
            .filter(|p| p.is_file())
            .ok_or(ERROR_PLACE)?;
        let made = kit::from_sheet(&path, &call.name).map_err(|_| ERROR_PLACE)?;
        let (plan, rows) = made.ok_or(ERROR_TEMPLATE)?;
        let table = plan
            .tables
            .first()
            .map(|t| t.id.clone())
            .unwrap_or_default();
        (plan, vec![(table, rows)], "sheet".to_owned())
    };
    let made = kit::start(&place.documents(), &place.runtime, &plan, &rows, &fallback);
    let dir = made.map_err(|e| match e {
        AppError::NoRuntime => ERROR_RUNTIME,
        _ => ERROR_PACK,
    })?;
    Ok(AppStarted {
        project: place.place_of(&dir).ok_or(ERROR_PACK)?,
        summary: change::summary(&plan),
    })
}

/// `app_change`: the plan after the steps (or after taking the last change back).
pub fn app_change(place: &Place, call: &ChangeApp) -> Result<AppChanged, u32> {
    let dir = project_dir(place, &call.project)?;
    if call.steps.len() > MAX_STEPS_TEXT {
        return Ok(AppChanged {
            refused: format!("the steps are longer than {MAX_STEPS_TEXT} bytes"),
            ..AppChanged::default()
        });
    }
    let done = if call.undo {
        kit::undo(&dir)
    } else {
        kit::change(&dir, &call.steps)
    };
    Ok(match done.map_err(|_| ERROR_PLAN)? {
        kit::Changed::Kept(summary) => AppChanged {
            summary,
            refused: String::new(),
        },
        kit::Changed::Refused(refused) => AppChanged {
            summary: kit::load(&dir)
                .map(|p| change::summary(&p))
                .unwrap_or_default(),
            refused,
        },
    })
}

/// `app_show`: the plan of a kit app in words.
pub fn app_show(place: &Place, call: &ShowApp) -> Result<AppShown, u32> {
    let dir = project_dir(place, &call.project)?;
    let plan = kit::load(&dir).map_err(|_| ERROR_PLAN)?;
    Ok(AppShown {
        summary: change::summary(&plan),
    })
}

fn respond<C: Call>(request: IncomingRequest, work: impl FnOnce(C) -> Result<C::Reply, u32>) {
    let _ = request.respond(|call: C| work(call).map_err(ErrorCode::Service));
}

/// Answers one request of the service.
pub fn serve(place: &Place, request: IncomingRequest, installer: Installer) {
    let method = request.method().to_owned();
    if method == CheckProject::METHOD {
        respond(request, |c: CheckProject| check(place, &c.project));
    } else if method == BuildPackage::METHOD {
        respond(request, |c: BuildPackage| build(place, &c.project));
    } else if method == InstallPackage::METHOD {
        respond(request, |c: InstallPackage| {
            install(place, &c.package, installer)
        });
    } else if method == AppTemplates::METHOD {
        respond(request, |_: AppTemplates| Ok(app_templates()));
    } else if method == StartApp::METHOD {
        let lang = ultar_i18n::Lang::from_env();
        respond(request, |c: StartApp| app_start(place, &c, lang));
    } else if method == ChangeApp::METHOD {
        respond(request, |c: ChangeApp| app_change(place, &c));
    } else if method == ShowApp::METHOD {
        respond(request, |c: ShowApp| app_show(place, &c));
    } else {
        let _ = request.fail(ErrorCode::UnknownMethod);
    }
}
