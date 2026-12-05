//! Baut die Rechenkerne `shaders/*.comp` mit `glslc` zu SPIR-V und bettet sie ein.
//! Ergebnis: `$OUT_DIR/shaders.rs` mit `pub fn spirv(name) -> Option<&'static [u8]>`.
//! `glslc` kann ueber die Umgebungsvariable `GLSLC` ersetzt werden.

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(env::var("OUT_DIR")?);
    let dir = PathBuf::from("shaders");
    let glslc = env::var("GLSLC").unwrap_or_else(|_| "glslc".into());
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-env-changed=GLSLC");

    // Ohne glslc (z. B. Bau des ganzen Arbeitsbereichs auf einem Rechner ohne Vulkan-SDK) bleibt das Crate baubar:
    // der Grafikweg meldet dann zur Laufzeit, dass keine Kerne eingebettet sind.
    if Command::new(&glslc).arg("--version").output().is_err() {
        println!("cargo:warning=ultar-infer: {glslc} nicht gefunden – Grafik-Kerne werden nicht eingebettet");
        let src = "/// Eingebettetes SPIR-V nach Kernname (ohne glslc gebaut: leer).\npub fn spirv(_name: &str) -> Option<&'static [u8]> {\n    None\n}\n/// Alle Kernnamen\npub const NAMES: &[&str] = &[];\n";
        fs::write(out.join("shaders.rs"), src)?;
        return Ok(());
    }

    let mut names = Vec::new();
    let mut entries = Vec::new();
    for e in fs::read_dir(&dir).map_err(|e| format!("shaders/ fehlt: {e}"))? {
        entries.push(e?.path());
    }
    entries.sort();
    for p in entries {
        println!("cargo:rerun-if-changed={}", p.display());
        if p.extension().is_none_or(|x| x != "comp") {
            continue;
        }
        let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
            continue;
        };
        compile(&glslc, &dir, &p, &out.join(format!("{stem}.spv")))?;
        names.push(stem);
    }
    write_index(&out, &names)
}

/// Uebersetzt einen Kern `p` mit glslc nach `spv`
fn compile(glslc: &str, dir: &Path, p: &Path, spv: &Path) -> Result<(), Box<dyn Error>> {
    let res = Command::new(glslc)
        .args(["-O", "--target-env=vulkan1.3", "-I"])
        .arg(dir)
        .arg("-o")
        .arg(spv)
        .arg(p)
        .output()
        .map_err(|e| format!("{glslc} nicht startbar: {e}"))?;
    if !res.status.success() {
        return Err(format!(
            "glslc {}:\n{}{}",
            p.display(),
            String::from_utf8_lossy(&res.stdout),
            String::from_utf8_lossy(&res.stderr)
        )
        .into());
    }
    Ok(())
}

/// Schreibt `shaders.rs` mit `spirv(name)` und `NAMES`
fn write_index(out: &Path, names: &[String]) -> Result<(), Box<dyn Error>> {
    let mut src = String::from("/// Eingebettetes SPIR-V nach Kernname (Dateiname ohne `.comp`).\npub fn spirv(name: &str) -> Option<&'static [u8]> {\n    Some(match name {\n");
    for n in names {
        src.push_str(&format!(
            "        \"{n}\" => include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{n}.spv\")),\n"
        ));
    }
    src.push_str("        _ => return None,\n    })\n}\n");
    src.push_str(&format!(
        "/// Alle Kernnamen\npub const NAMES: &[&str] = &{names:?};\n"
    ));
    fs::write(out.join("shaders.rs"), src)?;
    Ok(())
}
