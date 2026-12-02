//! The check of `launchtest` for a package that brings its own program: the launcher
//! unpacks the payload into its program tree, the app runs it from `/app` in its cell,
//! and an uninstall removes it.

use super::{install, output, start, wait_app, Packages, Run, CALL, TESTAPP};
use std::os::unix::fs::MetadataExt;
use ultar_bus::messages::launcher::{Exit, InstanceState as S, Uninstall};
use ultar_bus::Client;

const APP: &str = "store.tool";

/// A store package whose payload holds the test app as `bin/app`.
fn package(run: &Run, packages: &Packages) -> Result<String, String> {
    let src = run.at("own-src");
    std::fs::create_dir_all(src.join("bin")).map_err(|e| e.to_string())?;
    std::fs::copy(run.bin.join(TESTAPP), src.join("bin/app")).map_err(|e| e.to_string())?;
    let text = format!(
        "id = \"{APP}\"\nversion = \"1.0.0\"\nkind = \"native\"\nname = \"app.{APP}.name\"\n\
         exec = \"/app/bin/app\"\nargs = [\"info\"]\n"
    );
    let manifest = run.at("own.toml");
    let out = run.at("own.uap");
    std::fs::write(&manifest, text).map_err(|e| e.to_string())?;
    ultar_pkg::pack_and_sign(&manifest, &src, &out, &packages.store)?;
    Ok(out.display().to_string())
}

/// Installs, runs and removes the package; the program only ever lies in the launcher's tree.
pub fn own_program(run: &Run, packages: &Packages, admin: &Client) -> Result<(), String> {
    let uid = install(admin, package(run, packages)?)?;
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
