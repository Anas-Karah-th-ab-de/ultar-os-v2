//! Erzeugen für den Dienst (`gpu::stream`) gegen die einfache Rechnung Schritt für Schritt.
//! Braucht ein Vulkan-Gerät (auch lavapipe) und die Testmodelle aus `tools/mini-model.py`:
//! `ULTAR_INFER_MINI=<mini.gguf>` (Zufallsgewichte) und `ULTAR_INFER_ECHO=<echo.gguf>` (`--echo`, Entwurf
//! trifft). Fehlt eins davon, wird der Test übersprungen.

use std::path::Path;

use ultar_infer::gguf::Gguf;
use ultar_infer::gpu::model::{GpuModel, Opts};
use ultar_infer::gpu::stream::{argmax, End, Greedy, Policy, Session, SessionOpts, ASK_EVERY};
use ultar_infer::vk::{self, Ctx, Weights};

struct Loaded {
    ctx: Ctx,
    g: Gguf,
    w: Weights,
}

fn load(var: &str) -> Option<Loaded> {
    let p = std::env::var(var).ok()?;
    let ctx = match vk::open() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("kein Vulkan-Geraet ({e}) – Test uebersprungen");
            return None;
        }
    };
    let g = Gguf::open(Path::new(&p)).expect("gguf");
    let w = Weights::load(&ctx, &g, Path::new(&p)).expect("Gewichte");
    Some(Loaded { ctx, g, w })
}

/// Greedy, aber jedes Token mit id % 5 == 0 verboten (außer den Ende-Token)
struct NoFives {
    eos: Vec<u32>,
}
impl Policy for NoFives {
    fn greedy(&self) -> bool {
        true
    }
    fn allows(&self, t: u32) -> bool {
        !t.is_multiple_of(5) || self.eos.contains(&t)
    }
    fn accept(&mut self, _: u32) {}
    fn choose(&mut self, l: &[f32]) -> Option<u32> {
        argmax(l, |t| self.allows(t))
    }
}

/// Bezug: Schritt für Schritt mit allen Logits, Argmax über die zugelassenen
fn reference(l: &Loaded, prompt: &[u32], n: usize, ok: &dyn Fn(u32) -> bool) -> Vec<u32> {
    let opts = Opts {
        q8: false,
        ctx: 1536,
        profile: false,
        snapshots: false,
        kv32: false,
        q8moe: false,
    };
    let mut m = GpuModel::new(&l.ctx, &l.g, &l.w, opts).expect("Modell");
    m.reset().expect("reset");
    m.prefill(prompt, 16).expect("prefill");
    let mut out = vec![];
    let mut logits = m.logits(0).expect("logits");
    while out.len() < n {
        let t = argmax(&logits, ok).expect("zugelassen");
        out.push(t);
        logits = m.step_logits(t).expect("step");
    }
    out
}

/// Eine Sitzung wie im Dienst
fn served<'a>(l: &'a Loaded, draft: u32) -> Session<'a> {
    Session::new(&l.ctx, &l.g, &l.w, SessionOpts { ctx: 1536, draft }).expect("Sitzung")
}

/// Dieselbe, aber die Entwürfe hängen nicht an ihrer Sicherheit: die ist bei den Testmodellen zu klein, und dann
/// gäbe es keine Runde mit angenommenen Entwürfen zu prüfen.
fn session<'a>(l: &'a Loaded, draft: u32) -> Session<'a> {
    let mut s = served(l, draft);
    s.set_gate(None);
    s
}

fn gen(
    s: &mut Session,
    prompt: &[u32],
    mark: Option<usize>,
    n: u32,
    pol: &mut dyn Policy,
) -> Vec<u32> {
    let mut seen = vec![];
    let r = s
        .generate(prompt, mark, n, &[], pol, &mut |t| {
            seen.extend(t);
            true
        })
        .expect("erzeugen");
    assert_eq!(r.end, End::Length);
    assert_eq!(seen, r.tokens, "Empfänger bekommt genau die Ausgabe");
    r.tokens
}

fn prompt(seed: u32, n: usize) -> Vec<u32> {
    (0..n as u32)
        .map(|i| (i * 37 + seed * 11 + 3) % 260)
        .collect()
}

fn check_model(var: &str, expect_accepts: bool) {
    let Some(l) = load(var) else {
        eprintln!("{var} fehlt – Test uebersprungen");
        return;
    };
    let p = prompt(1, 21);
    let free = reference(&l, &p, 20, &|_| true);
    let guarded = reference(&l, &p, 20, &|t| !t.is_multiple_of(5));
    for (draft, mut s) in [
        (0, session(&l, 0)),
        (4, session(&l, 4)),
        (4, served(&l, 4)),
    ] {
        assert_eq!(s.has_mtp(), draft > 0);
        assert_eq!(
            gen(&mut s, &p, None, 20, &mut Greedy),
            free,
            "greedy, Entwurf {draft}"
        );
        let mut nf = NoFives { eos: vec![] };
        assert_eq!(
            gen(&mut s, &p, None, 20, &mut nf),
            guarded,
            "Wächter, Entwurf {draft}"
        );
    }
    let mut s = session(&l, 4);
    let mut st = 0;
    s.generate(&p, None, 20, &[], &mut Greedy, &mut |_| true)
        .map(|r| st = r.spec.accepted)
        .expect("erzeugen");
    if expect_accepts {
        assert!(st > 10, "Echo-Modell: Entwürfe werden angenommen ({st})");
    }
}

/// Ein Test für alles: zwei Vulkan-Geräte in parallelen Test-Fäden brachen lavapipe ab (SIGSEGV)
#[test]
fn erzeugen_fuer_den_dienst() {
    check_model("ULTAR_INFER_MINI", false);
    check_model("ULTAR_INFER_ECHO", true);
    resume();
    cancelled_while_reading();
    another_prompt_between();
}

/// OFFEN-PLAN 7.35 (c): Wer beim Einlesen des Prompts nicht mehr wartet, beendet es nach höchstens
/// `ASK_EVERY` Token; das Eingelesene bleibt brauchbar und die nächste Antwort ist dieselbe wie sonst.
fn cancelled_while_reading() {
    for var in ["ULTAR_INFER_ECHO", "ULTAR_INFER_MINI"] {
        let Some(l) = load(var) else {
            eprintln!("{var} fehlt – Test uebersprungen");
            return;
        };
        for draft in [4, 0] {
            let long = prompt(6, 5 * ASK_EVERY + 7);
            let mut s = session(&l, draft);
            let mut asked = 0;
            let run = s
                .generate(&long, None, 12, &[], &mut Greedy, &mut |t| {
                    assert_eq!(t, None, "kein Token vor dem Ende des Einlesens");
                    asked += 1;
                    asked < 3
                })
                .expect("abgebrochen");
            assert_eq!((run.end, run.tokens.len(), asked), (End::Stopped, 0, 3));
            let mut out = vec![];
            let again = s
                .generate(&long, None, 12, &[], &mut Greedy, &mut |t| {
                    out.extend(t);
                    true
                })
                .expect("noch einmal");
            let cached = again.cached as usize;
            assert_eq!(cached, 2 * ASK_EVERY, "{var}: nur der Rest wird gelesen");
            assert_eq!(out, reference(&l, &long, 12, &|_| true), "{var} {draft}");
        }
    }
}

/// Eine fremde Anfrage ohne Sicherungspunkt überschreibt die KV-Einträge: der alte Punkt gilt nicht mehr.
fn another_prompt_between() {
    for var in ["ULTAR_INFER_ECHO", "ULTAR_INFER_MINI"] {
        let Some(l) = load(var) else {
            eprintln!("{var} fehlt – Test uebersprungen");
            return;
        };
        for draft in [4, 0] {
            let a = prompt(2, 40);
            let with = |seed| [a.clone(), prompt(seed, 9)].concat();
            let mut s = session(&l, draft);
            gen(&mut s, &with(3), Some(a.len()), 6, &mut Greedy);
            gen(&mut s, &prompt(7, 60), None, 6, &mut Greedy);
            let p = with(5);
            let out = gen(&mut s, &p, Some(a.len()), 12, &mut Greedy);
            assert_eq!(out, reference(&l, &p, 12, &|_| true), "{var} {draft}");
        }
    }
}

/// Wiederaufnahme: Gespräch geht weiter (Stand der letzten Anfrage) und Sicherungspunkt (gleicher Anfang)
fn resume() {
    for var in ["ULTAR_INFER_ECHO", "ULTAR_INFER_MINI"] {
        let Some(l) = load(var) else {
            eprintln!("{var} fehlt – Test uebersprungen");
            return;
        };
        for draft in [4, 0] {
            let a = prompt(2, 40);
            let mut p1 = a.clone();
            p1.extend(prompt(3, 9));
            let mut s = session(&l, draft);
            let o1 = gen(&mut s, &p1, Some(a.len()), 12, &mut Greedy);
            // (a) weiter im Gespräch: alter Prompt + Antwort + Neues
            let mut p2 = p1.clone();
            p2.extend(&o1);
            p2.extend(prompt(4, 5));
            let o2 = gen(&mut s, &p2, None, 12, &mut Greedy);
            assert_eq!(
                o2,
                reference(&l, &p2, 12, &|_| true),
                "{var}: weiter, Entwurf {draft}"
            );
            // (b) neue Nachricht nach demselben Anfang: Sicherungspunkt
            let mut p3 = a.clone();
            p3.extend(prompt(5, 7));
            let mut nf = NoFives { eos: vec![] };
            let o3 = gen(&mut s, &p3, Some(a.len()), 12, &mut nf);
            assert_eq!(
                o3,
                reference(&l, &p3, 12, &|t| !t.is_multiple_of(5)),
                "{var}: Sicherungspunkt, Entwurf {draft}"
            );
        }
    }
}
