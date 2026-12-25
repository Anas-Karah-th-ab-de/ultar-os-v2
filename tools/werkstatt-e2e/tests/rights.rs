//! What an app made from a template declares is what the device lets it do: the launcher admits its
//! manifest in the profile of apps this device made, and the rules that ship let it make every call
//! the manifest names – nothing is declared that would fail on the device.

use ultar_appbuilder::{kit, project};
use ultar_appkit::{i18n, templates};
use ultar_bus::{Identity, Policy};
use ultar_launcher::manifest::Manifest;
use ultar_launcher::profile::ProfileName;
use ultar_ui::Lang;

const POLICY: &str = include_str!("../../../rootfs/etc/ultar/bus-policy.toml");

#[test]
fn every_template_is_admitted_and_may_do_what_it_declares() {
    let dir = std::env::temp_dir().join(format!("ultar-werkstatt-rights-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let runtime = dir.join("runtime");
    std::fs::write(&runtime, b"\x7fELF runtime").unwrap();
    let policy = Policy::from_toml_str(POLICY).unwrap();
    let tr = i18n::translator(Lang::En);
    let mut cameras = 0;
    // one line per template, its id first
    let all = templates::describe();
    let ids = all.lines().filter_map(|line| line.split_once(':'));
    let ids: Vec<&str> = ids.map(|(id, _)| id).collect();
    assert!(ids.len() >= 5, "{ids:?}");
    for id in ids {
        let plan = templates::make(id, &format!("Probe {id}"), &tr).unwrap();
        let made = kit::start(&dir, &runtime, &plan, &[], id).unwrap();
        let checked = project::check(&made).unwrap();
        let text = std::fs::read(checked.manifest()).unwrap();
        let manifest = Manifest::parse(&text).unwrap();
        assert!(
            manifest.id.as_str().starts_with("local."),
            "{}",
            manifest.id.as_str()
        );
        let profile = ProfileName::Standard.profile();
        assert_eq!(profile.admit(&manifest), Ok(()), "{id}");
        cameras += usize::from(manifest.camera);
        let app = Identity::new(&format!("app.{}", manifest.id.as_str())).unwrap();
        for call in manifest.bus.iter().filter(|b| !b.contains(':')) {
            let (service, method) = call.split_once('.').unwrap();
            assert!(policy.may_call(&app, service, method), "{id}: {call}");
        }
    }
    assert!(cameras >= 1, "the stock template scans");
    std::fs::remove_dir_all(dir).unwrap();
}
