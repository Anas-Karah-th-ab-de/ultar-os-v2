//! `catalog-sign CATALOGUE KEY-FILE` – writes `CATALOGUE.sig` with the private key (hex, as
//! `upkg-keygen` prints it) in KEY-FILE. For sticks with a throw-away key
//! (`tools/kern-test/apps-funktion.sh`, part "laden"); the store's catalogue is signed on the
//! release server.

use std::process::ExitCode;
use ultar_catalog::sign::sign_catalog;

fn sign(catalogue: &str, key: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(key).map_err(|e| format!("{key}: {e}"))?;
    let bytes = hex::decode(text.trim()).map_err(|e| format!("{key}: {e}"))?;
    let seed = <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| format!("{key}: no key"))?;
    let body = std::fs::read(catalogue).map_err(|e| format!("{catalogue}: {e}"))?;
    let blob = sign_catalog(&body, &ed25519_dalek::SigningKey::from_bytes(&seed));
    std::fs::write(format!("{catalogue}.sig"), blob).map_err(|e| format!("{catalogue}.sig: {e}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [catalogue, key] = args.as_slice() else {
        eprintln!("usage: catalog-sign CATALOGUE KEY-FILE");
        return ExitCode::from(2);
    };
    match sign(catalogue, key) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("catalog-sign: {error}");
            ExitCode::FAILURE
        }
    }
}
