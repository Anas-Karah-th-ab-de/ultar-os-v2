//! `catalog-check CATALOGUE TRUSTED-DIR` – what a Store makes of a published catalogue: its
//! signature (`CATALOGUE.sig`, `ultar-catalog-v1`) against the keys in TRUSTED-DIR and the body
//! through the same parser. Prints one line per runtime component (`id arch version package
//! size_download sha256 archive size_archive sha256_archive provides`) and the number of apps.
//! A tool for `tools/release/component-e2e.sh`; it reads only.

use std::process::ExitCode;
use ultar_catalog::sign::verify_signature;
use ultar_catalog::Catalog;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [catalogue, trusted] = args.as_slice() else {
        eprintln!("usage: catalog-check CATALOGUE TRUSTED-DIR");
        return ExitCode::from(2);
    };
    let (Ok(body), Ok(blob)) = (
        std::fs::read(catalogue),
        std::fs::read_to_string(format!("{catalogue}.sig")),
    ) else {
        eprintln!("catalog-check: cannot read {catalogue} or its .sig");
        return ExitCode::FAILURE;
    };
    match verify_signature(&body, &blob, std::path::Path::new(trusted)) {
        Ok(key) => println!("signature ok (key {})", key.unwrap_or_default()),
        Err(error) => {
            eprintln!("catalog-check: signature: {error:?}");
            return ExitCode::FAILURE;
        }
    }
    let catalog = match Catalog::parse(&String::from_utf8_lossy(&body)) {
        Ok(catalog) => catalog,
        Err(error) => {
            eprintln!("catalog-check: parse: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    for c in &catalog.components {
        println!(
            "component {} {} {} {} {} {} {} {} {} [{}]",
            c.entry.id,
            c.arch,
            c.entry.version.as_deref().unwrap_or("-"),
            c.entry.pin.package.as_deref().unwrap_or("-"),
            c.entry.size_download.unwrap_or_default(),
            c.entry.pin.sha256.as_deref().unwrap_or("-"),
            c.archive.archive,
            c.archive.size_archive,
            c.archive.sha256_archive,
            c.provides.join(",")
        );
    }
    println!("apps {}", catalog.apps.len());
    ExitCode::SUCCESS
}
