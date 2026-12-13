//! Revoked keys on the Ultar kernel (B-06, `src/revoked.rs`), in the format production reads.
//!
//! A second system key signs the probe [`PROBE_SIGNED`] (installed: the key counts). Then a list
//! `ultar-revoked 1` with serial 1 revoking that key, signed with the run's system key, is put
//! where the Store publishes it (`<publish_root>/store/ultar-revoked.list` + `.sig`). After it:
//! a package of the revoked key is refused at installation and not recorded; the same manifest
//! signed with the system key is installed (so the refusal is the key's); the launcher has taken
//! the list over into its state (`<state_dir>/revoked.list`: verifies, serial 1, the key
//! revoked); the installed [`PROBE_SIGNED`] is refused at start and does not run. The apps of the
//! system key then start with the list in force (the run that follows in `appstest`).

use super::{app, Run, CALL};
use std::path::PathBuf;
use ultar_bus::messages::launcher::{Install, Role, Start, ERROR_PACKAGE_REFUSED};
use ultar_bus::{BusError, Client, ErrorCode};
use ultar_pkg::revoke;

/// Installed before the list; must not start after it.
const PROBE_SIGNED: &str = "widerruf-alt";
/// Must not be installed after the list with the revoked key.
const PROBE_REFUSED: &str = "widerruf-neu";
/// The second system key, the one the list revokes.
const PROBE_KEY: &str = "widerruf-probe.ed25519";

/// A system app's manifest for a probe: the program of the first app, no permissions.
fn probe_manifest(run: &Run, id: &str, first: &str) -> Result<PathBuf, String> {
    let text = std::fs::read_to_string(run.apps.join(format!("{first}.toml")))
        .map_err(|e| format!("{first}: manifest {e}"))?;
    let exec = text
        .lines()
        .find(|l| l.starts_with("exec = "))
        .ok_or_else(|| format!("{first}: manifest without exec"))?;
    let manifest = run.at(&format!("{id}.toml"));
    std::fs::write(
        &manifest,
        format!(
            "id = \"{id}\"\nversion = \"1.0.0\"\npublisher = \"km-code-craft\"\nkind = \"native\"\n\
             name = \"app.{id}.name\"\n{exec}\nargs = []\n\n[permissions]\n\n[limits]\nmemory_mb = 64\n"
        ),
    )
    .map_err(|e| format!("{id}: manifest {e}"))?;
    Ok(manifest)
}

/// Packs the probe `id` signed with `secret` and asks the launcher to install it.
fn probe_install(
    run: &Run,
    admin: &Client,
    id: &str,
    first: &str,
    secret: &str,
) -> Result<Result<String, BusError>, String> {
    let manifest = probe_manifest(run, id, first)?;
    let package = run.at(&format!("{id}.uap"));
    ultar_pkg::pack_and_sign(&manifest, &run.at("payload"), &package, secret)
        .map_err(|e| format!("{id}: sign {e}"))?;
    let install = Install {
        package: package.display().to_string(),
    };
    Ok(admin.call(&install, CALL).map(|reply| reply.app))
}

/// Whether the launcher answered "package refused" (`launcher.error.revoked` is one of its
/// reasons; the bus carries only the code, the controls around each call tell them apart).
fn package_refused<T>(answer: &Result<T, BusError>) -> bool {
    matches!(
        answer,
        Err(BusError::Remote(ErrorCode::Service(code))) if *code == ERROR_PACKAGE_REFUSED
    )
}

/// Whether an instance of `id` runs.
fn runs(admin: &Client, id: &str) -> Result<bool, String> {
    Ok(app(admin, id)?
        .instances
        .iter()
        .any(|i| i.state.is_active()))
}

/// Puts the list revoking `public` (signed with `system`) where the Store publishes it;
/// answers the list's body.
fn publish(run: &Run, public: &str, system: &str) -> Result<Vec<u8>, String> {
    let body = revoke::list_body(1, &[public.trim()]).ok_or("list body")?;
    let blob = revoke::sign_list_hex(&body, system)?;
    let dir = run.at("data/publish/store");
    std::fs::create_dir_all(&dir).map_err(|e| format!("publish {e}"))?;
    let sig = format!("{}{}", revoke::CANDIDATE_FILE, revoke::SIG_SUFFIX);
    std::fs::write(dir.join(revoke::CANDIDATE_FILE), &body).map_err(|e| format!("list {e}"))?;
    std::fs::write(dir.join(sig), blob).map_err(|e| format!("list {e}"))?;
    Ok(body)
}

/// The list the launcher keeps in force verifies, has serial 1 and revokes only the key of
/// `body`; answers the key's identity.
fn in_force(run: &Run, body: &[u8]) -> Result<String, String> {
    use sha2::Digest as _;
    let list = revoke::RevocationList::parse(body).ok_or("list parse")?;
    let key: String = sha2::Sha256::digest(list.keys[0])
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let revoked = revoke::load(
        &run.at("etc/trusted-keys").join(revoke::BASE_FILE),
        &run.at("data/launcher/revoked.list"),
        &run.at("etc/trusted-keys/system"),
    )
    .map_err(|e| format!("list in force: {e}"))?;
    if revoked.serial() != 1 || revoked.len() != 1 || !revoked.revokes_fingerprint(&key) {
        return Err(format!(
            "list in force: serial {} keys {}",
            revoked.serial(),
            revoked.len()
        ));
    }
    Ok(key)
}

/// `launcher.start` of [`PROBE_SIGNED`] is refused and nothing of it runs.
fn start_refused(admin: &Client) -> Result<(), String> {
    if runs(admin, PROBE_SIGNED)? {
        return Err(format!("{PROBE_SIGNED} runs before its start"));
    }
    let start = Start {
        app: PROBE_SIGNED.into(),
        role: Role::Ui,
        activation_token: None,
        uri: None,
        new_window: false,
    };
    let started = admin.call(&start, CALL);
    if !package_refused(&started) {
        return Err(format!(
            "start {PROBE_SIGNED} of the revoked key: {started:?}"
        ));
    }
    if runs(admin, PROBE_SIGNED)? {
        return Err(format!("{PROBE_SIGNED} of the revoked key runs"));
    }
    Ok(())
}

/// The check (module documentation); `first`: the app whose program the probes name,
/// `system`: the run's system key (private, hex). Answers the words of the verdict line.
pub(super) fn check(
    run: &Run,
    admin: &Client,
    first: &str,
    system: &str,
) -> Result<String, String> {
    let (secret, public) = ultar_pkg::keygen();
    std::fs::write(run.at("etc/trusted-keys/system").join(PROBE_KEY), &public)
        .map_err(|e| format!("key {e}"))?;
    match probe_install(run, admin, PROBE_SIGNED, first, &secret)? {
        Ok(app) if app == PROBE_SIGNED => {}
        other => return Err(format!("{PROBE_SIGNED} before the list: {other:?}")),
    }
    let body = publish(run, &public, system)?;
    let refused = probe_install(run, admin, PROBE_REFUSED, first, &secret)?;
    if !package_refused(&refused) {
        return Err(format!("{PROBE_REFUSED} of the revoked key: {refused:?}"));
    }
    if app(admin, PROBE_REFUSED).is_ok() {
        return Err(format!("{PROBE_REFUSED} of the revoked key is installed"));
    }
    match probe_install(run, admin, PROBE_REFUSED, first, system)? {
        Ok(app) if app == PROBE_REFUSED => {}
        other => return Err(format!("{PROBE_REFUSED} of the system key: {other:?}")),
    }
    let key = in_force(run, &body)?;
    start_refused(admin)?;
    Ok(format!(
        "installation-verweigert {PROBE_REFUSED} start-verweigert {PROBE_SIGNED} \
         liste-uebernommen serial=1 schluessel={}",
        &key[..16]
    ))
}
