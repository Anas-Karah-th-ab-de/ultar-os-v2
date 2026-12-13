//! The NPU path: the same models, translated for the NPU ahead of time on the build machine
//! (`tools/npu/blobs.py`, files `npu/<name>.blob` beside the models) and run there through
//! `ultar-hal-npu`, so reading text leaves the processor and the graphics unit free. Without an
//! NPU, its runtime or a blob, everything stays on the processor (`tract`), as before.
//! `ULTAR_OCR_NPU=0` keeps it off.

use std::path::Path;
use std::sync::Arc;
use tract_onnx::prelude::{TractError, TractResult};
use ultar_hal_npu::{Net, Npu};

/// The NPU, if it is there, allowed and its runtime loads.
pub fn open() -> Option<Arc<Npu>> {
    if std::env::var("ULTAR_OCR_NPU").is_ok_and(|v| v == "0") {
        return None;
    }
    Npu::open().ok().map(Arc::new)
}

/// The blob `dir/npu/<name>.blob` loaded on the NPU (`None`: no file, or it does not load).
pub fn load(npu: &Arc<Npu>, dir: &Path, name: &str) -> Option<Net> {
    let blob = ultar_hal_npu::read_blob(&dir.join("npu").join(format!("{name}.blob"))).ok()?;
    Net::load(npu, &blob).ok()
}

/// Runs `net` with `input` as its only input and gives its first output.
pub fn run(net: &mut Net, input: &[f32]) -> TractResult<Vec<f32>> {
    let npu = |e: ultar_hal_npu::NpuError| TractError::msg(e.to_string());
    net.input(0, input).map_err(npu)?;
    net.run().map_err(npu)?;
    net.output(0).map_err(npu)
}
