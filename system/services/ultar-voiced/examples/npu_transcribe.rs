//! Whisper auf der NPU von Hand, ohne Bus und Dienst – für den Lauf am Gerät:
//!
//! ```text
//! cargo run --release -p ultar-voiced --example npu_transcribe -- <netze> <aufnahme.wav> <sprache> [modell] [runden]
//! ```
//!
//! `<netze>` ist der Ordner mit `whisper-<name>-{enc,kv,dec}.blob` (`tools/npu/whisper.py`, am Gerät
//! `/data/ultar/models/voice/npu`). Schreibt den Text jeder Runde und ihre Zeit; die erste Runde lädt die Netze.

use std::time::Instant;
use ultar_voiced::audio::decode_wav;
use ultar_voiced::engine::Transcriber;
use ultar_voiced::npu_whisper::NpuWhisper;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        return Err(
            "Aufruf: npu_transcribe <netze> <aufnahme.wav> <sprache> [modell] [runden]".into(),
        );
    }
    let bytes = std::fs::read(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
    let wav = decode_wav(&bytes).ok_or("keine WAV-Datei")?;
    let model = args.get(3).map_or("", String::as_str);
    let rounds: usize = args.get(4).and_then(|r| r.parse().ok()).unwrap_or(3);
    let npu = NpuWhisper::new(std::path::Path::new(&args[0]));
    if !npu.installed(model) {
        // warum: die NPU selbst oder die Netze
        let why = match ultar_hal_npu::Npu::open() {
            Ok(_) => "NPU da, Netze fehlen".to_string(),
            Err(e) => e.to_string(),
        };
        return Err(format!("keine NPU oder keine Netze in {} ({why})", args[0]));
    }
    println!("Modell: {}", npu.resolve(model).unwrap_or_default());
    for round in 1..=rounds {
        let start = Instant::now();
        let text = npu
            .transcribe(&wav.samples, wav.rate, &args[2], model)
            .map_err(|e| e.to_string())?;
        let t = npu.last_times().unwrap_or_default();
        println!(
            "Runde {round}: {:.3} s  {text}  (Encoder {:.0} ms, {} Decoder-Schritte {:.0} ms)",
            start.elapsed().as_secs_f32(),
            t.encode.as_secs_f64() * 1e3,
            t.steps,
            t.decode.as_secs_f64() * 1e3
        );
    }
    Ok(())
}
