//! Am Rechner mit NPU: `ULTAR_NPU_BLOB=<netz.blob> cargo test -p ultar-hal-npu -- --nocapture` laedt das
//! Netz, rechnet zweimal mit derselben Eingabe und verlangt endliche, gleiche Ausgaben. Ohne Variable: nichts.

use ultar_hal_npu::{Net, Npu, Precision};

#[test]
fn blob_runs_twice_with_equal_outputs() {
    let Ok(path) = std::env::var("ULTAR_NPU_BLOB") else {
        eprintln!("ULTAR_NPU_BLOB nicht gesetzt – uebersprungen");
        return;
    };
    let blob = std::fs::read(&path).expect("Blob lesen");
    let npu = std::sync::Arc::new(Npu::open().expect("NPU oeffnen"));
    let mut net = Net::load(&npu, &blob).expect("Netz laden");
    let ins: Vec<_> = net.args().filter(|a| !a.output).cloned().collect();
    for (i, a) in ins.iter().enumerate() {
        assert_eq!(a.precision, Precision::F32, "Eingang {}", a.name);
        let x: Vec<f32> = (0..a.len()).map(|k| (k % 97) as f32 / 97.0).collect();
        net.input(i, &x).expect("Eingang");
    }
    let outs = net.args().filter(|a| a.output).count();
    let t = std::time::Instant::now();
    net.run().expect("rechnen");
    let first: Vec<Vec<f32>> = (0..outs).map(|i| net.output(i).expect("Ausgang")).collect();
    net.run().expect("rechnen");
    eprintln!(
        "{path}: {} Eingaenge, {outs} Ausgaenge, zwei Laeufe {:?}",
        ins.len(),
        t.elapsed()
    );
    for (i, f) in first.iter().enumerate() {
        assert!(f.iter().all(|v| v.is_finite()), "Ausgang {i} endlich");
        assert_eq!(f, &net.output(i).expect("Ausgang"), "Ausgang {i} gleich");
    }
}
