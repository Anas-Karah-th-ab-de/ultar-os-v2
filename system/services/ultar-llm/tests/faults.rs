//! OFFEN-PLAN 5.1e: der echte Dienst (`ultar-llm serve`) über seinen Unix-Socket, wenn etwas
//! schiefgeht – kein Modell, keine Modelldatei, beschädigt, zu wenig Speicher, abgebrochen,
//! abgestürzt: jedes Mal eine schnelle Antwort mit dem Grund (`error.reason`), kein Hänger, und
//! die nächste Anfrage geht. Läuft in jedem Bau: was hier geprüft wird, kommt vor dem Rechenkern
//! oder läuft mit der Test-Engine (`mock:`).

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Service {
    dir: PathBuf,
    child: Child,
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn spawn(dir: &Path) -> Child {
    let socket = dir.join("llm.sock");
    let _ = std::fs::remove_file(&socket);
    let child = Command::new(env!("CARGO_BIN_EXE_ultar-llm"))
        .args(["serve", "--listen", ""])
        .arg("--config")
        .arg(dir.join("llm.toml"))
        .arg("--socket")
        .arg(&socket)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let begun = Instant::now();
    while UnixStream::connect(&socket).is_err() {
        assert!(
            begun.elapsed() < Duration::from_secs(20),
            "Dienst startet nicht"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    child
}

/// Der Dienst mit `config`; Modellordner ist `<dir>/models`.
fn service(tag: &str, config: &str) -> Service {
    let dir = std::env::temp_dir().join(format!("ultar-llm-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("models")).unwrap();
    let models = dir.join("models");
    // Akku und Hitze des Prüfrechners spielen keine Rolle
    let text = format!(
        "model_dirs = [\"{}\"]\nmin_battery = 0\nmax_temp_c = 0.0\n{config}\n",
        models.display()
    );
    std::fs::write(dir.join("llm.toml"), text).unwrap();
    let child = spawn(&dir);
    Service { dir, child }
}

impl Service {
    fn connect(&self) -> UnixStream {
        let s = UnixStream::connect(self.dir.join("llm.sock")).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        s
    }

    fn send(&self, words: &str, stream: bool) -> UnixStream {
        let body = serde_json::json!({
            "messages": [{"role": "user", "content": words}], "stream": stream,
        })
        .to_string();
        let mut s = self.connect();
        write!(
            s,
            "POST /v1/chat/completions HTTP/1.1\r\nHost: llm\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        s
    }

    fn ask(&self, words: &str, stream: bool) -> String {
        let mut reply = String::new();
        self.send(words, stream).read_to_string(&mut reply).unwrap();
        reply
    }

    /// Der Grund, mit dem eine Anfrage abgelehnt wird – ganz und als Strom derselbe.
    fn reason(&self) -> String {
        let reasons = [false, true].map(|stream| {
            let begun = Instant::now();
            let reply = self.ask("hallo", stream);
            assert!(begun.elapsed() < Duration::from_secs(5), "{reply}");
            assert!(reply.starts_with("HTTP/1.1 503"), "{reply}");
            let body = reply.split("\r\n\r\n").nth(1).unwrap();
            let value: serde_json::Value = serde_json::from_str(body).unwrap();
            value["error"]["reason"].as_str().unwrap().to_owned()
        });
        assert_eq!(reasons[0], reasons[1]);
        reasons[0].clone()
    }
}

#[test]
fn fehlt_beschaedigt_oder_zu_gross_wird_je_mit_grund_gesagt() {
    let s = service("grund", "");
    assert_eq!(s.reason(), "missing", "leerer Ordner");
    let file = s.dir.join("models/klein.gguf");
    std::fs::write(&file, b"<html>404 not found</html>").unwrap();
    assert_eq!(s.reason(), "damaged", "keine Modelldatei");
    std::fs::write(&file, b"GG").unwrap();
    assert_eq!(s.reason(), "damaged", "abgeschnitten");
    // die Datei verschwindet wieder: der Dienst merkt es bei der nächsten Anfrage
    std::fs::remove_file(&file).unwrap();
    assert_eq!(s.reason(), "missing");
}

#[test]
fn zu_wenig_speicher_wird_vor_dem_laden_gesagt() {
    // eine Reserve, die kein Rechner hat
    let s = service("speicher", "mem_reserve_mb = 1000000000");
    std::fs::write(s.dir.join("models/klein.gguf"), b"GGUF rest").unwrap();
    assert_eq!(s.reason(), "memory");
}

#[test]
fn ein_abbruch_mitten_in_der_antwort_gibt_das_modell_sofort_frei() {
    let s = service("abbruch", "model = \"mock:slow\"");
    // 200 Wörter zu je 100 ms: 20 s
    let long = "wort ".repeat(200);
    let mut first = s.send(&long, true);
    let mut some = [0u8; 400];
    assert!(first.read(&mut some).unwrap() > 0);
    drop(first);
    let begun = Instant::now();
    let reply = s.ask("kurz", true);
    assert!(
        reply.contains("echo:") && reply.contains("[DONE]"),
        "{reply}"
    );
    let waited = begun.elapsed();
    assert!(
        waited < Duration::from_secs(5),
        "wartete {waited:?} auf eine Antwort für niemanden"
    );
}

/// OFFEN-PLAN 7.35 (c): dasselbe, solange der Prompt noch eingelesen wird und kein Wort da ist.
#[test]
fn ein_abbruch_beim_einlesen_gibt_das_modell_sofort_frei() {
    let s = service("einlesen", "model = \"mock:read\"");
    // 200 Wörter Prompt zu je 100 ms: 20 s ohne ein Wort der Antwort
    let mut first = s.send(&"wort ".repeat(200), true);
    let mut some = [0u8; 400];
    assert!(first.read(&mut some).unwrap() > 0, "der Kopf kommt gleich");
    drop(first);
    let begun = Instant::now();
    let reply = s.ask("kurz", true);
    assert!(
        reply.contains("echo:") && reply.contains("[DONE]"),
        "{reply}"
    );
    let waited = begun.elapsed();
    assert!(
        waited < Duration::from_secs(5),
        "wartete {waited:?} auf einen Prompt für niemanden"
    );
}

#[test]
fn nach_einem_absturz_mitten_in_der_antwort_geht_der_neustart() {
    let mut s = service("absturz", "model = \"mock:slow\"");
    let mut running = s.send(&"wort ".repeat(200), true);
    let mut some = [0u8; 400];
    assert!(running.read(&mut some).unwrap() > 0);
    s.child.kill().unwrap();
    s.child.wait().unwrap();
    // die Verbindung endet, sie hängt nicht – und ohne [DONE] ist es keine ganze Antwort
    let begun = Instant::now();
    let mut rest = Vec::new();
    let _ = running.read_to_end(&mut rest);
    assert!(begun.elapsed() < Duration::from_secs(5));
    assert!(!String::from_utf8_lossy(&rest).contains("[DONE]"));
    // der alte Socket liegt noch da: der neue Dienst räumt ihn weg
    s.child = spawn(&s.dir);
    assert!(s.ask("wieder da", true).contains("[DONE]"));
}
