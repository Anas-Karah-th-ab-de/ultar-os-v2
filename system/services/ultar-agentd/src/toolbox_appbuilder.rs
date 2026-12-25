//! The App-Builder's agent actions (its manifest's `[agent]`, APP-RULES §9): three tools that
//! are typed calls to the bus service `appbuilder`, which the App-Builder offers from its own
//! cell (`ultar-appbuilder-agent`), started by the launcher when a call finds nobody – as the
//! office suite's service ([`BusTools::wake`]).
//!
//! Apps the person wishes (WERKSTATT-PLAN stage W2): `app_start` lays out a project from the
//! closest template or a sheet, `app_change` extends it in checked steps where the template
//! lacks something (or takes the last change back), `app_templates` and `app_show` only look.
//! The project is then built and installed with the two confirmed tools below – the app
//! runs in its own cell with its own data area and asks for the documents like any app.
//!
//! `check_project` only looks. `build_package` and `install_package` are dangerous tools: the
//! person confirms each in the system dialog first. Before that a build is checked – the
//! App-Builder answers and the project has no findings – so nobody confirms what cannot
//! happen; a package must be named as a build names it. The installation itself is checked
//! once more by the launcher (signature, an administrator).

use crate::toolbox::{done, BusTools};
use crate::toolbox_office::away;
use crate::tools::{Call as ToolCall, Outcome, APPBUILDER_AWAY};
use std::time::Duration;
use ultar_bus::messages::appbuilder::{
    self, package_ok, project_ok, sheet_ok, AppTemplates, BuildPackage, ChangeApp, CheckProject,
    InstallPackage, ProjectReport, ShowApp, StartApp,
};
use ultar_bus::{BusError, Call, ErrorCode};

/// What a tool tells when the project is not named as a folder of the documents.
const NO_PROJECT: &str =
    "project must be a folder of the documents as files://documents/<folder>, e.g. files://documents/Apps/notes";
/// What `app_start` tells without exactly one of template and sheet.
const NO_START: &str = "app_start needs either a template (stock, appointments, tasks, invoices, contacts) or a sheet, not both";
/// What `app_start` tells for a sheet that is not one of the documents.
const NO_SHEET: &str =
    "sheet must be a file of the documents as files://documents/<file>.xlsx or .csv";
/// What a tool tells when the package is not named as a build named it.
const NO_PACKAGE: &str = "package must be the place build_package told, files://documents/<folder>/out/<id>-<version>.uap";

/// What `install_package` tells when the app's name is somebody else's on this device.
const NAME_TAKEN: &str = "not installed: somebody else built an app of this name on this device \
     already, and two cannot share it. Tell the person so and offer another name (the same with 2 \
     after it, or one they choose); when they agree, app_change with steps \
     [{\"op\":\"rename\",\"name\":\"<the new name>\"}], then build_package and \
     install_package again";

/// What a failed call tells the model.
fn failure(error: &BusError) -> &'static str {
    match error {
        error if away(error) => APPBUILDER_AWAY,
        BusError::Remote(ErrorCode::Service(appbuilder::ERROR_PLACE)) => {
            "the App-Builder cannot use this place: it is not there, not a project folder of the documents, or something in it is a link"
        }
        BusError::Remote(ErrorCode::Service(appbuilder::ERROR_KEY)) => {
            "the App-Builder could not read or make the developer key"
        }
        BusError::Remote(ErrorCode::Service(appbuilder::ERROR_PACK)) => {
            "the package could not be packed, signed or verified; nothing was kept"
        }
        BusError::Remote(ErrorCode::Service(appbuilder::ERROR_LAUNCHER)) => {
            "the App-Builder found no launcher to install with"
        }
        BusError::Remote(ErrorCode::Service(appbuilder::ERROR_REFUSED)) => {
            "the launcher refused the package: its key is not trusted on this device, or no administrator confirmed"
        }
        BusError::Remote(ErrorCode::Service(appbuilder::ERROR_NAME_TAKEN)) => NAME_TAKEN,
        BusError::Remote(ErrorCode::Service(appbuilder::ERROR_TEMPLATE)) => {
            "no app was made: there is no such template, the name is missing or too long, or the sheet holds no table"
        }
        BusError::Remote(ErrorCode::Service(appbuilder::ERROR_RUNTIME)) => {
            "no app was made: the App-Builder lacks the runtime for apps from templates; it needs to be installed again"
        }
        BusError::Remote(ErrorCode::Service(appbuilder::ERROR_PLAN)) => {
            "this project is not an app made with app_start, or its plan cannot be read"
        }
        _ => "the App-Builder could not do this",
    }
}

fn report(r: &ProjectReport) -> String {
    if r.issues.is_empty() {
        format!(
            "the project passed the check: app {} version {}",
            r.id, r.version
        )
    } else {
        format!("the project has problems: {}", r.issues.join(", "))
    }
}

impl BusTools<'_> {
    fn appbuilder<C: Call>(&self, call: &C) -> Result<C::Reply, BusError> {
        let wait = Duration::from_millis(appbuilder::CALL_TIMEOUT_MS);
        self.wake(appbuilder::APP, call, wait)
    }

    fn check_project(&self, project: &str) -> Outcome {
        if !project_ok(project) {
            return done(false, NO_PROJECT);
        }
        let check = CheckProject {
            project: project.to_owned(),
        };
        match self.appbuilder(&check) {
            Ok(r) => done(r.issues.is_empty(), &report(&r)),
            Err(error) => done(false, failure(&error)),
        }
    }

    fn app_templates(&self) -> Outcome {
        match self.appbuilder(&AppTemplates {}) {
            Ok(l) => done(
                true,
                &format!("templates:\n{}parts:\n{}", l.templates, l.parts),
            ),
            Err(error) => done(false, failure(&error)),
        }
    }

    fn app_start(&self, call: &ToolCall) -> Outcome {
        let (template, sheet) = (call.arg("template").trim(), call.arg("sheet").trim());
        if sheet.is_empty() == template.is_empty() {
            return done(false, NO_START);
        }
        if !sheet.is_empty() && !sheet_ok(sheet) {
            return done(false, NO_SHEET);
        }
        let start = StartApp {
            template: if sheet.is_empty() {
                template.to_owned()
            } else {
                String::new()
            },
            sheet: sheet.to_owned(),
            name: call.arg("name").trim().to_owned(),
        };
        match self.appbuilder(&start) {
            Ok(s) => done(
                true,
                &format!(
                    "made the app project {}; build_package builds it, install_package installs it for testing\n{}",
                    s.project, s.summary
                ),
            ),
            Err(error) => done(false, failure(&error)),
        }
    }

    fn app_change(&self, project: &str, steps: &str) -> Outcome {
        if !project_ok(project) {
            return done(false, NO_PROJECT);
        }
        let undo = steps.trim().eq_ignore_ascii_case("undo");
        let change = ChangeApp {
            project: project.to_owned(),
            steps: if undo {
                String::new()
            } else {
                steps.to_owned()
            },
            undo,
        };
        match self.appbuilder(&change) {
            Ok(c) if c.refused.is_empty() => {
                done(true, &format!("changed; the app now:\n{}", c.summary))
            }
            Ok(c) => done(
                false,
                &format!(
                    "nothing changed: {}\nthe app is still:\n{}",
                    c.refused, c.summary
                ),
            ),
            Err(error) => done(false, failure(&error)),
        }
    }

    fn app_show(&self, project: &str) -> Outcome {
        if !project_ok(project) {
            return done(false, NO_PROJECT);
        }
        let show = ShowApp {
            project: project.to_owned(),
        };
        match self.appbuilder(&show) {
            Ok(s) => done(true, &s.summary),
            Err(error) => done(false, failure(&error)),
        }
    }

    /// Only ever reached after the person confirmed.
    fn build_package(&self, project: &str) -> Outcome {
        let build = BuildPackage {
            project: project.to_owned(),
        };
        match self.appbuilder(&build) {
            Ok(b) if b.issues.is_empty() => done(
                true,
                &format!("built and signed with the key {}: {}", b.key, b.package),
            ),
            Ok(b) => done(
                false,
                &format!(
                    "nothing was built; the project has problems: {}",
                    b.issues.join(", ")
                ),
            ),
            Err(error) => done(false, failure(&error)),
        }
    }

    /// Only ever reached after the person confirmed.
    fn install_package(&self, package: &str) -> Outcome {
        let install = InstallPackage {
            package: package.to_owned(),
        };
        match self.appbuilder(&install) {
            Ok(i) => done(true, &format!("installed for testing: the app {}", i.app)),
            Err(error) => done(false, failure(&error)),
        }
    }

    /// The refusal before the system dialog (`None`: the person may be asked): a build needs
    /// the App-Builder and a project without findings; a package its place.
    pub(crate) fn appbuilder_before_dialog(&self, name: &str, call: &ToolCall) -> Option<Outcome> {
        match name {
            "build_package" => {
                let checked = self.check_project(call.arg("project"));
                (checked.0 != ultar_bus::messages::agent::StepOutcome::Done).then_some(checked)
            }
            "install_package" if !package_ok(call.arg("package")) => Some(done(false, NO_PACKAGE)),
            _ => None,
        }
    }

    /// The App-Builder's tools; `None` for every other tool.
    pub(crate) fn run_appbuilder(&self, name: &str, call: &ToolCall) -> Option<Outcome> {
        Some(match name {
            "check_project" => self.check_project(call.arg("project")),
            "build_package" => self.build_package(call.arg("project")),
            "install_package" => self.install_package(call.arg("package")),
            "app_templates" => self.app_templates(),
            "app_start" => self.app_start(call),
            "app_change" => self.app_change(call.arg("project"), call.arg("steps")),
            "app_show" => self.app_show(call.arg("project")),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::{find, Limits, Risk};
    use ultar_bus::messages::agent::Area;

    /// The manifest's `[agent]`: `check_project` free, the other two confirmed; all three
    /// closed when the person switches the apps off for the helper or lets it only look.
    #[test]
    fn the_manifest_levels_are_the_tools_levels() {
        let risk = |name: &str| find(name).map(|t| (t.area, t.risk));
        assert_eq!(risk("check_project"), Some((Area::Apps, Risk::Reads)));
        assert_eq!(risk("build_package"), Some((Area::Apps, Risk::Dangerous)));
        assert_eq!(risk("install_package"), Some((Area::Apps, Risk::Dangerous)));
        assert_eq!(risk("app_start"), Some((Area::Apps, Risk::Changes)));
        assert_eq!(risk("app_change"), Some((Area::Apps, Risk::Changes)));
        assert_eq!(risk("app_templates"), Some((Area::Apps, Risk::Reads)));
        assert_eq!(risk("app_show"), Some((Area::Apps, Risk::Reads)));
        let manifest = include_str!("../../../../apps/ultar-appbuilder/ultar-app.toml");
        assert!(manifest.contains("actions     = [\"check_project\"]"));
        assert!(manifest.contains("confirm     = [\"build_package\", \"install_package\"]"));
        let only_looking = Limits {
            read_only: true,
            ..Limits::default()
        };
        let off = Limits {
            off: vec![Area::Apps],
            ..Limits::default()
        };
        for name in ["build_package", "install_package"] {
            assert!(only_looking.closes(find(name).unwrap()).is_some(), "{name}");
        }
        for name in ["check_project", "build_package", "install_package"] {
            assert!(off.closes(find(name).unwrap()).is_some(), "{name}");
        }
        assert!(only_looking
            .closes(find("check_project").unwrap())
            .is_none());
    }

    #[test]
    fn a_missing_app_builder_is_told_apart_from_a_refusal() {
        let gone = BusError::Remote(ErrorCode::UnknownService);
        assert_eq!(failure(&gone), APPBUILDER_AWAY);
        assert_eq!(
            crate::tools::fixed_answer(failure(&gone)),
            Some("agent.appbuilder.unavailable")
        );
        for code in 1..=9 {
            let told = failure(&BusError::Remote(ErrorCode::Service(code)));
            assert_ne!(told, APPBUILDER_AWAY, "{code}");
            assert_eq!(crate::tools::fixed_answer(told), None, "{code}");
        }
        let passed = ProjectReport {
            id: "acme.notes".into(),
            version: "1.2.3".into(),
            issues: Vec::new(),
        };
        assert!(report(&passed).contains("acme.notes version 1.2.3"));
        let broken = ProjectReport {
            issues: vec!["bad-id".into(), "no-icon".into()],
            ..ProjectReport::default()
        };
        assert_eq!(report(&broken), "the project has problems: bad-id, no-icon");
    }
}
