//! Am Rechner mit NPU: `ULTAR_NPU_BLOB=<netz.blob> cargo test -p ultar-hal-npu --test argnames -- --nocapture`
//! listet die Argumente des Netzes (Name, Richtung, Form, Format) in der Reihenfolge des Blobs.

use ultar_hal_npu::{Net, Npu};

#[test]
fn list_args() {
    let Ok(path) = std::env::var("ULTAR_NPU_BLOB") else {
        return;
    };
    let npu = std::sync::Arc::new(Npu::open().expect("NPU"));
    let net = Net::load(&npu, &std::fs::read(&path).expect("Blob")).expect("Netz");
    for a in net.args() {
        eprintln!(
            "{} {} {:?} {:?}",
            if a.output { "out" } else { "in " },
            a.name,
            a.dims,
            a.precision
        );
    }
}
