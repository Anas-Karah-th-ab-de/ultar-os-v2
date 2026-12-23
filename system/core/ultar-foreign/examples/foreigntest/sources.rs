//! The area's own sources (`foreign-e2e.sh`, OFFEN-PLAN 2.17).

use super::*;
use ultar_bus::messages::foreign::Failure;
use ultar_foreign::sources::{install_args, Apt, UPGRADE};

/// The area's own sources rest meanwhile: the emulated network has only the probe's archive.
fn only_the_probe(base: &str, list: &str) -> String {
    format!(
        "mkdir -p /etc/apt/ultar-aside && for f in /etc/apt/sources.list /etc/apt/sources.list.d/*; do \
         [ -e $f ] && mv $f /etc/apt/ultar-aside/; done; echo 'deb [trusted=yes] {base}/eins ./' > {list}"
    )
}

/// The area's own sources as they were.
fn own_sources_back(list: &str) -> String {
    format!(
        "rm -f {list}; for f in /etc/apt/ultar-aside/*; do case $f in */sources.list) mv $f /etc/apt/;; \
         *) mv $f /etc/apt/sources.list.d/;; esac; done; rmdir /etc/apt/ultar-aside"
    )
}

/// `package` is installed in the version `want` (`None`: not at all).
fn is_version(apt: &Apt, package: &str, want: Option<&str>) -> Result<(), String> {
    let is = apt.version(package);
    if is.as_deref() == want {
        Ok(())
    } else {
        Err(format!("{package}: {is:?}, expected {want:?}"))
    }
}

/// `script` in the installation's cell of `area`.
fn in_area(helper: &Path, area: &Path, script: &str) -> Result<String, String> {
    let command = ["/bin/sh", "-c", script];
    cell(helper, Mode::Install, area, None, &command)
}

/// The area's sources behind the barrier "internet only" (`src/sources.rs`): the list, a package by
/// its name with a dependency, a `.deb` in the inbox whose dependency only the sources have, an
/// update of the area – from the archive at `base` (a public address of the emulated network,
/// `foreign-e2e.sh`), and that the packages' scripts had no network.
pub fn source_checks(helper: &Path, area: &Path, base: &str, report: &mut Report) {
    let list = "/etc/apt/sources.list.d/ultar-probe.list";
    let shell = |script: &str| in_area(helper, area, script);
    if let Err(e) = shell(&only_the_probe(base, list)) {
        report.line("sources-list", Err(e));
        return;
    }
    // (there from the checks of a `.deb` already, unless they were left out: no cell without it)
    let inbox = std::env::temp_dir().join("ft-inbox");
    let _ = std::fs::create_dir_all(&inbox);
    let apt = Apt {
        helper,
        area,
        inbox: Some(&inbox),
    };
    let version = |package: &str, want| is_version(&apt, package, want);
    let quiet = |_: u8| {};
    let failed = |e| format!("{e:?}");
    let guard = apt.has_network().then_some(()).ok_or("no cell".to_owned());
    report.line("sources-cell-with-barrier", guard);
    let by_name = apt
        .with_sources(&install_args("probe-eins"), false, &quiet)
        .map_err(failed)
        .and_then(|_| version("probe-eins", Some("1.0")))
        .and_then(|()| version("probe-teil", Some("1.0")));
    report.line("sources-package-by-name", by_name);
    // its script tried to reach the archive's address and must have failed
    let alone = shell("cat /var/lib/probe-eins.netz").and_then(|o| shows(o, "kein netz"));
    report.line("sources-scripts-without-network", alone);
    let unknown = match apt.with_sources(&install_args("probe-gibtesnicht"), false, &quiet) {
        Err(Failure::Refused) => Ok(()),
        other => Err(format!("{other:?}")),
    };
    report.line("sources-unknown-package-refused", unknown);
    let deb = std::fs::create_dir_all(&inbox)
        .and_then(|()| std::fs::copy("/data/foreign/probe-datei.deb", inbox.join("package.deb")))
        .map_err(|e| e.to_string())
        .and_then(|_| {
            let target = format!("{INBOX_IN_CELL}/package.deb");
            apt.with_sources(&install_args(&target), false, &quiet)
                .map_err(failed)
        })
        .and_then(|_| version("probe-datei", Some("1.0")))
        .and_then(|()| version("probe-mehr", Some("1.0")));
    report.line("sources-dependency-of-a-file", deb);
    let update = shell(&format!("echo 'deb [trusted=yes] {base}/zwei ./' > {list}"))
        .and_then(|_| apt.with_sources(&UPGRADE, true, &quiet).map_err(failed))
        .and_then(|_| version("probe-eins", Some("2.0")));
    report.line("sources-update-of-the-area", update);
    // an address the archive does not answer at: an error, and nothing changes
    let dead =
        shell(&format!("echo 'deb [trusted=yes] {base}/weg ./' > {list}")).and_then(|_| match apt
            .with_sources(&UPGRADE, true, &quiet)
        {
            Err(Failure::Network) => version("probe-eins", Some("2.0")),
            other => Err(format!("{other:?}")),
        });
    report.line("sources-gone-is-an-error", dead);
    let _ = shell(&own_sources_back(list));
}
