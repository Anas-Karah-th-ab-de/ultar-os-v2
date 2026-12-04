//! The check of `launchtest` for a package that brings its own program: the launcher
//! unpacks the payload into its program tree, the app runs it from `/app` in its cell,
//! an update replaces only the program (the app's data stays), and an uninstall removes it.

use super::{install, output, start, wait_app, Packages, Run, CALL, TESTAPP};
use std::os::unix::fs::MetadataExt;
use ultar_bus::messages::launcher::{Exit, InstanceState as S, Uninstall};
use ultar_bus::Client;

const APP: &str = "store.tool";

/// A store package (version `version`) whose payload holds the test app as `bin/app`.
fn package(run: &Run, packages: &Packages, version: &str) -> Result<String, String> {
    let src = run.at(&format!("own-src-{version}"));
    std::fs::create_dir_all(src.join("bin")).map_err(|e| e.to_string())?;
    std::fs::copy(run.bin.join(TESTAPP), src.join("bin/app")).map_err(|e| e.to_string())?;
    let text = format!(
        "id = \"{APP}\"\nversion = \"{version}\"\nkind = \"native\"\nname = \"app.{APP}.name\"\n\
         exec = \"/app/bin/app\"\nargs = [\"info\"]\n"
    );
    let manifest = run.at(&format!("own-{version}.toml"));
    let out = run.at(&format!("own-{version}.uap"));
    std::fs::write(src.join("version"), version).map_err(|e| e.to_string())?;
    std::fs::write(&manifest, text).map_err(|e| e.to_string())?;
    ultar_pkg::pack_and_sign(&manifest, &src, &out, &packages.store)?;
    Ok(out.display().to_string())
}

/// An update replaces the program and nothing else: what lies in the app's data area stays,
/// and so does its user id.
fn update_keeps_data(
    run: &Run,
    packages: &Packages,
    admin: &Client,
    uid: u32,
) -> Result<(), String> {
    let note = run.at("data/appdata").join(APP).join("note");
    std::fs::write(&note, "kept").map_err(|e| format!("own: data area: {e}"))?;
    let again = install(admin, package(run, packages, "1.1.0")?)?;
    let version = run.at("data/programs").join(APP).join("version");
    let now = std::fs::read_to_string(&version).unwrap_or_default();
    let kept = std::fs::read_to_string(&note).unwrap_or_default();
    if again != uid || now != "1.1.0" || kept != "kept" {
        return Err(format!(
            "own: update: uid {again} (was {uid}), version {now:?}, data {kept:?}"
        ));
    }
    println!("LAUNCHER: update 1.0.0 -> 1.1.0 kept the app's data and user id");
    Ok(())
}

/// Installs, runs, updates and removes the package; the program only ever lies in the launcher's tree.
pub fn own_program(run: &Run, packages: &Packages, admin: &Client) -> Result<(), String> {
    let uid = install(admin, package(run, packages, "1.0.0")?)?;
    let program = run.at("data/programs").join(APP).join("bin/app");
    let meta = std::fs::metadata(&program).map_err(|e| format!("own: not unpacked: {e}"))?;
    // the launcher's file, not the app's: the app cannot change its own program
    if meta.uid() == uid || meta.mode() & 0o022 != 0 {
        return Err(format!(
            "own: program owner {} mode {:o}",
            meta.uid(),
            meta.mode()
        ));
    }
    start(admin, APP)?;
    let exit = wait_app(admin, APP, &[S::Stopped, S::Crashed])?;
    let line = output(admin, APP, "TESTAPP uid=")?;
    println!("LAUNCHER: own program: {line}");
    for want in [
        format!("uid={uid} "),
        format!("app={APP}"),
        "root_readonly=true".into(),
    ] {
        if !line.contains(&want) {
            return Err(format!("own: {want:?} missing in {line:?}"));
        }
    }
    if exit != Some(Exit::Code(0)) {
        return Err(format!("own: end {exit:?}"));
    }
    update_keeps_data(run, packages, admin, uid)?;
    admin
        .call(
            &Uninstall {
                app: APP.into(),
                keep_data: false,
            },
            CALL,
        )
        .map_err(|e| format!("own: uninstall {e}"))?;
    if run.at("data/programs").join(APP).exists() {
        return Err("own: program left after the uninstall".into());
    }
    Ok(())
}
