//! `ultar-voiced` – the voice control service (see the library documentation).
//!
//! ```text
//! ultar-voiced --bus PATH --state DIR [--models DIR] [--npu-models DIR] [--whisper PATH] [--espeak PATH]
//!              [--espeak-data DIR] [--port N] [--threads N] [--selection FILE] [--log-socket PATH]
//!              [--token-file PATH]
//! ```
//! `--models` holds the `ggml-<name>.bin` files, `--npu-models` (default `<models>/npu`) the
//! whisper networks for the NPU (`whisper-<name>-{enc,kv,dec}.blob`, used first when the NPU is there), `--whisper` is the speech-to-text server
//! program of the package `whisper`. `--espeak` names a stand-in of the tests in place of the image's speech output, which
//! runs in its cell (`ultar_speech`).

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use ultar_svckit::msg::Msg;
use ultar_voiced::engine::Fallback;
use ultar_voiced::espeak::EspeakSpeaker;
use ultar_voiced::models::ModelCatalog;
use ultar_voiced::npu_whisper::NpuWhisper;
use ultar_voiced::state::Store;
use ultar_voiced::whisper::WhisperServer;
use ultar_voiced::VoiceService;

/// Where the packages put their programs.
const WHISPER: &str = "/pkg/whisper/bin/whisper-server";
const MODELS: &str = "/data/ultar/voice/models";
/// The loopback port of the speech-to-text server.
const PORT: u16 = 38_080;
const THREADS: u32 = 4;

/// The options of the command line.
const OPTIONS: [&str; 9] = [
    "state",
    "models",
    "npu-models",
    "whisper",
    "espeak",
    "espeak-data",
    "port",
    "threads",
    "selection",
];

fn main() -> ExitCode {
    // started as the cell of the speech output, not as the service
    if let Some(code) = ultar_speech::cell::enter() {
        return code;
    }
    npu_build();
    ultar_svckit::main("ultar-voiced", &OPTIONS, None, |args, _| {
        let state = args.required_path("state").map_err(|_| Msg::BadArguments)?;
        let path = |name: &str, default: &str| -> Result<PathBuf, Msg> {
            Ok(args
                .path(name)
                .map_err(|_| Msg::BadArguments)?
                .unwrap_or_else(|| default.into()))
        };
        let number = |name: &str| -> Result<Option<u32>, Msg> {
            args.option(name)
                .map(|v| v.parse::<u32>().map_err(|_| Msg::BadArguments))
                .transpose()
        };
        let models_dir = path("models", MODELS)?;
        let npu_dir = args
            .path("npu-models")
            .map_err(|_| Msg::BadArguments)?
            .unwrap_or_else(|| models_dir.join("npu"));
        let models = ModelCatalog::new(&models_dir).with_npu(&npu_dir);
        let port = number("port")?
            .map(|p| u16::try_from(p).map_err(|_| Msg::BadArguments))
            .transpose()?
            .unwrap_or(PORT);
        let server = WhisperServer::new(
            path("whisper", WHISPER)?,
            models.clone(),
            port,
            number("threads")?.unwrap_or(THREADS),
        );
        let stt = Fallback {
            first: NpuWhisper::new(&npu_dir),
            second: server,
        };
        let data = args.path("espeak-data").map_err(|_| Msg::BadArguments)?;
        let tts = match args.path("espeak").map_err(|_| Msg::BadArguments)? {
            Some(program) => EspeakSpeaker::new(program, data),
            None => EspeakSpeaker::shipped(),
        };
        Ok(VoiceService::new(
            store(
                &state,
                args.path("selection").map_err(|_| Msg::BadArguments)?,
            ),
            Arc::new(stt),
            Arc::new(tts),
            models,
        ))
    })
}

/// The state below `state`; at the first start with the installer's "Hey KM" from `record`
/// (owned by root, written by the first start, read once).
fn store(state: &std::path::Path, record: Option<PathBuf>) -> Store {
    let store = Store::new(state);
    if let Some(record) = record {
        store.take_installer_choice(&record, 0);
    }
    store
}

/// Mit den Paketen der NPU rechnet der NPU-Bau dieses Dienstes (`ultar_hal_npu::handover`); kehrt nur zurueck,
/// wenn nicht uebergeben wurde.
fn npu_build() {
    #[cfg(unix)]
    if let Some(why) = ultar_hal_npu::handover::hand_over(
        "ultar-voiced",
        &std::env::args().skip(1).collect::<Vec<_>>(),
    ) {
        eprintln!("ultar-voiced: {why} - Spracherkennung ohne NPU");
    }
}
