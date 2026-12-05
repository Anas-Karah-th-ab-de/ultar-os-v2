//! Baut die Rechenkerne `shaders/*.comp` mit `glslc` zu SPIR-V und bettet sie ein.
//! Ergebnis: `$OUT_DIR/shaders.rs` mit `pub fn spirv(name) -> Option<&'static [u8]>`.
//! `glslc` kann ueber die Umgebungsvariable `GLSLC` ersetzt werden.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let dir = PathBuf::from("shaders");
    let glslc = env::var("GLSLC").unwrap_or_else(|_| "glslc".into());
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-env-changed=GLSLC");

    // Ohne glslc (z. B. Bau des ganzen Arbeitsbereichs auf einem Rechner ohne Vulkan-SDK) bleibt das Crate baubar:
    // der Grafikweg meldet dann zur Laufzeit, dass keine Kerne eingebettet sind.
    if Command::new(&glslc).arg("--version").output().is_err() {
        println!("cargo:warning=ultar-infer: {glslc} nicht gefunden – Grafik-Kerne werden nicht eingebettet");
        let src = "/// Eingebettetes SPIR-V nach Kernname (ohne glslc gebaut: leer).\npub fn spirv(_name: &str) -> Option<&'static [u8]> {\n    None\n}\n/// Alle Kernnamen\npub const NAMES: &[&str] = &[];\n";
        fs::write(out.join("shaders.rs"), src).unwrap();
        return;
    }

    let mut names = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(&dir)
        .expect("shaders/ fehlt")
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        println!("cargo:rerun-if-changed={}", p.display());
        if p.extension().map_or(true, |x| x != "comp") {
            continue;
        }
        let stem = p.file_stem().unwrap().to_string_lossy().into_owned();
        let spv = out.join(format!("{stem}.spv"));
        let res = Command::new(&glslc)
            .args(["-O", "--target-env=vulkan1.3", "-I"])
            .arg(&dir)
            .arg("-o")
            .arg(&spv)
            .arg(&p)
            .output()
            .unwrap_or_else(|e| panic!("{glslc} nicht startbar: {e}"));
        if !res.status.success() {
            panic!(
                "glslc {}:\n{}{}",
                p.display(),
                String::from_utf8_lossy(&res.stdout),
                String::from_utf8_lossy(&res.stderr)
            );
        }
        names.push(stem);
    }

    let mut src = String::from("/// Eingebettetes SPIR-V nach Kernname (Dateiname ohne `.comp`).\npub fn spirv(name: &str) -> Option<&'static [u8]> {\n    Some(match name {\n");
    for n in &names {
        src.push_str(&format!(
            "        \"{n}\" => include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{n}.spv\")),\n"
        ));
    }
    src.push_str("        _ => return None,\n    })\n}\n");
    src.push_str(&format!(
        "/// Alle Kernnamen\npub const NAMES: &[&str] = &{names:?};\n"
    ));
    fs::write(out.join("shaders.rs"), src).unwrap();
}
