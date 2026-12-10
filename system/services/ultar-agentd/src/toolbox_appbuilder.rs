//! The App-Builder's agent actions (its manifest's `[agent]`, APP-RULES §9): three tools that
//! are typed calls to the bus service `appbuilder`, which the App-Builder offers from its own
//! cell (`ultar-appbuilder-agent`), started by the launcher when a call finds nobody – as the
//! office suite's service ([`BusTools::wake`]).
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
    self, package_ok, project_ok, BuildPackage, CheckProject, InstallPackage, ProjectReport,
};
use ultar_bus::{BusError, Call, ErrorCode};

/// What a tool tells when the project is not named as a folder of the documents.
const NO_PROJECT: &str =
    "project must be a folder of the documents as files://documents/<folder>, e.g. files://documents/Apps/notes";
/// What a tool tells when the package is not named as a build named it.
const NO_PACKAGE: &str = "package must be the place build_package told, files://documents/<folder>/out/<id>-<version>.uap";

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
        for code in 1..=5 {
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
