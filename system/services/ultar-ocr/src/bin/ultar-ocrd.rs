//! `ultar-ocrd` – the text recognition service (see the library documentation).
//!
//! ```text
//! ultar-ocrd --bus PATH --models DIR [--log-socket PATH] [--token-file PATH]
//! ```

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::process::ExitCode;
use ultar_ocr::OcrService;
use ultar_svckit::msg::Msg;

fn main() -> ExitCode {
    // mit den Paketen der NPU rechnet der NPU-Bau (ultar_hal_npu::handover)
    #[cfg(unix)]
    if let Some(why) = ultar_hal_npu::handover::hand_over(
        "ultar-ocrd",
        &std::env::args().skip(1).collect::<Vec<_>>(),
    ) {
        eprintln!("ultar-ocrd: {why} - Texterkennung ohne NPU");
    }
    ultar_svckit::main("ultar-ocrd", &["models"], None, |args, _| {
        let dir = args
            .required_path("models")
            .map_err(|_| Msg::BadArguments)?;
        Ok(OcrService::new(dir))
    })
}
