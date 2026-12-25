//! Rechenkern-Schnittstelle. Eine `Session` = ein geladenes Modell mit Kontext; sie lebt nur im
//! Arbeits-Thread des Dienstes. Implementierungen: llama.cpp (`llama.rs`) und eine Test-Engine (`mock:`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Msg {
    pub role: String,
    pub content: String,
    /// Bilder zu dieser Nachricht (Dateipfade) – nur Modelle mit Projektor (mmproj) sehen sie
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
}

impl Msg {
    pub fn text(role: &str, content: &str) -> Self {
        Msg {
            role: role.into(),
            content: content.into(),
            images: Vec::new(),
        }
    }
    /// Inhalt mit einer Bildmarke je Bild davor (für Modelle mit Projektor)
    pub fn content_mm(&self) -> String {
        if self.images.is_empty() {
            return self.content.clone();
        }
        let marks: String = self
            .images
            .iter()
            .map(|_| format!("{MEDIA_MARKER}\n"))
            .collect();
        format!("{marks}{}", self.content)
    }
}

#[derive(Clone, Debug)]
pub struct GenParams {
    pub max_tokens: u32,
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: i32,
    pub min_p: f32,
    pub repeat_penalty: f32,
    pub seed: u32,
    pub stop: Vec<String>,
    /// GBNF-Grammatik (z. B. für reines JSON)
    pub grammar: Option<String>,
}

impl Default for GenParams {
    fn default() -> Self {
        Self {
            max_tokens: 512,
            temperature: 0.7,
            top_p: 0.9,
            top_k: 40,
            min_p: 0.05,
            repeat_penalty: 1.05,
            seed: 0xC0DE,
            stop: vec![],
            grammar: None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub prompt_tokens: u32,
    /// davon aus dem Zwischenspeicher übernommen (nicht neu gerechnet)
    pub cached_tokens: u32,
    pub completion_tokens: u32,
    pub prompt_ms: f64,
    pub gen_ms: f64,
    /// "stop" (Ende/Stoppwort) oder "length" (max_tokens/Kontext voll)
    pub finish: String,
}

impl Stats {
    pub fn prompt_tps(&self) -> f64 {
        let n = self.prompt_tokens.saturating_sub(self.cached_tokens) as f64;
        if self.prompt_ms > 0.0 {
            n * 1000.0 / self.prompt_ms
        } else {
            0.0
        }
    }
    pub fn gen_tps(&self) -> f64 {
        if self.gen_ms > 0.0 {
            self.completion_tokens as f64 * 1000.0 / self.gen_ms
        } else {
            0.0
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub path: String,
    pub engine: String,
    pub n_ctx: u32,
    pub n_params: u64,
    pub bytes: u64,
    pub threads: i32,
    pub load_ms: f64,
}

pub trait Session {
    fn info(&self) -> ModelInfo;
    /// Chatverlauf → Prompt-Text nach der Vorlage des Modells (endet mit dem Anfang der Assistenten-Antwort).
    fn chat_prompt(&self, msgs: &[Msg], json_only: bool) -> Result<String, String>;
    /// Text erzeugen. `sink` bekommt fertige Textstücke; gibt sie `false` zurück, wird abgebrochen.
    fn generate(
        &mut self,
        prompt: &str,
        p: &GenParams,
        sink: &mut dyn FnMut(&str) -> bool,
    ) -> Result<Stats, String>;
    /// Kann das Modell Bilder sehen (Projektor geladen)?
    fn vision(&self) -> bool {
        false
    }
    /// Erzeugen mit Bildern: `prompt` enthält für jedes Bild die Marke `MEDIA_MARKER` (in Reihenfolge von `images`).
    fn generate_mm(
        &mut self,
        _prompt: &str,
        _images: &[String],
        _p: &GenParams,
        _sink: &mut dyn FnMut(&str) -> bool,
    ) -> Result<Stats, String> {
        Err("this model cannot see images – install a vision model (e.g. ultar-llm pull qwen2.5-vl-3b)".into())
    }
}

/// Platzhalter für ein Bild im Prompt (wie llama.cpp mtmd)
pub const MEDIA_MARKER: &str = "<__media__>";

/// Grammatik für genau ein JSON-Objekt (aus llama.cpp grammars/json.gbnf).
pub const JSON_GBNF: &str = r#"root   ::= object
value  ::= object | array | string | number | ("true" | "false" | "null") ws
object ::= "{" ws ( string ":" ws value ("," ws string ":" ws value)* )? "}" ws
array  ::= "[" ws ( value ("," ws value)* )? "]" ws
string ::= "\"" ( [^"\\\x7F\x00-\x1F] | "\\" (["\\bfnrt] | "u" [0-9a-fA-F]{4}) )* "\"" ws
number ::= ("-"? ([0-9] | [1-9] [0-9]{0,15})) ("." [0-9]+)? ([eE] [-+]? [0-9] [1-9]{0,15})? ws
ws ::= | " " | "\n" [ \t]{0,20}
"#;

/// Zerlegt den erzeugten Text so, dass Stoppwörter nie (auch nicht teilweise) beim Empfänger ankommen
/// und UTF-8 nie mitten im Zeichen getrennt wird.
pub struct StopFilter {
    stops: Vec<String>,
    hold: usize,
    out: String,
    sent: usize,
    pending: Vec<u8>,
}

impl StopFilter {
    pub fn new(stops: &[String]) -> Self {
        let stops: Vec<String> = stops.iter().filter(|s| !s.is_empty()).cloned().collect();
        let hold = stops
            .iter()
            .map(|s| s.len())
            .max()
            .unwrap_or(1)
            .saturating_sub(1);
        Self {
            stops,
            hold,
            out: String::new(),
            sent: 0,
            pending: Vec::new(),
        }
    }

    /// Neue Bytes eines Tokens. Liefert (freizugebender Text, Stoppwort gefunden).
    pub fn push(&mut self, bytes: &[u8]) -> (String, bool) {
        self.pending.extend_from_slice(bytes);
        // gültiges UTF-8 übernehmen, angefangene Zeichen zurückhalten
        let valid = match std::str::from_utf8(&self.pending) {
            Ok(s) => s.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(e) => {
                // wirklich ungültig: ersetzen und weiter
                let n = e.valid_up_to() + e.error_len().unwrap_or(1);
                let s = String::from_utf8_lossy(&self.pending[..n]).into_owned();
                self.out.push_str(&s);
                self.pending.drain(..n);
                return self.release();
            }
        };
        let s = std::str::from_utf8(&self.pending[..valid])
            .unwrap()
            .to_string();
        self.pending.drain(..valid);
        self.out.push_str(&s);
        self.release()
    }

    fn release(&mut self) -> (String, bool) {
        let search_from = self.sent.saturating_sub(self.hold);
        for st in &self.stops {
            if let Some(i) = self.out[search_from..].find(st.as_str()) {
                let end = search_from + i;
                let r = self.out[self.sent..end.max(self.sent)].to_string();
                self.out.truncate(end);
                self.sent = self.out.len();
                return (r, true);
            }
        }
        let mut safe = self.out.len().saturating_sub(self.hold);
        while safe > self.sent && !self.out.is_char_boundary(safe) {
            safe -= 1;
        }
        if safe <= self.sent {
            return (String::new(), false);
        }
        let r = self.out[self.sent..safe].to_string();
        self.sent = safe;
        (r, false)
    }

    /// Rest am Ende freigeben.
    pub fn finish(&mut self) -> String {
        if !self.pending.is_empty() {
            let s = String::from_utf8_lossy(&self.pending).into_owned();
            self.pending.clear();
            self.out.push_str(&s);
        }
        let r = self.out[self.sent..].to_string();
        self.sent = self.out.len();
        r
    }

    pub fn text(&self) -> &str {
        &self.out
    }
}

/// Einfache ChatML-Vorlage (Qwen, viele andere) als Rückfall, wenn das Modell keine eigene mitbringt.
pub fn chatml(msgs: &[Msg]) -> String {
    let mut s = String::new();
    for m in msgs {
        s.push_str(&format!(
            "<|im_start|>{}\n{}<|im_end|>\n",
            m.role,
            m.content_mm()
        ));
    }
    s.push_str("<|im_start|>assistant\n");
    s
}

/// Der Prompt, nach dem das Modell sofort antwortet statt erst laut zu denken (Antwort als JSON,
/// `/no_think`; OFFEN-PLAN 5.1e). Woran ein denkendes Modell zu erkennen ist, steht in seiner
/// eigenen Chat-Vorlage (`tokenizer.chat_template`), nicht in seinem Namen; `arch` zählt nur, wenn
/// die Datei keine Vorlage hat. Der Denk-Block wird leer vorgegeben, wie es die Vorlagen bei
/// `enable_thinking=false` tun. Ein Modell ohne Denkphase bekommt den Prompt unverändert.
pub fn without_thinking(mut prompt: String, template: &str, arch: &str) -> String {
    // schon geschlossen (die Vorlage selbst gibt den leeren Block vor)
    if ["</think>", "[/THINK]"]
        .iter()
        .any(|end| prompt.trim_end().ends_with(end))
    {
        return prompt;
    }
    // die Vorlage öffnet den Block am Ende (DeepSeek-R1, QwQ): nur schließen
    if prompt.trim_end().ends_with("<think>") {
        prompt.truncate(prompt.trim_end().len());
        prompt.push_str("\n\n</think>\n\n");
        return prompt;
    }
    // Harmony (gpt-oss): der Antwortkanal statt des Denkkanals
    if template.contains("<|channel|>") && prompt.ends_with("<|start|>assistant") {
        prompt.push_str("<|channel|>final<|message|>");
        return prompt;
    }
    let thinks = template.contains("<think>") || (template.is_empty() && arch.starts_with("qwen3"));
    // nur am Anfang der Antwort, nie mitten in einem Text
    let opened = [
        "assistant\n",
        "Assistant｜>",
        "assistant<|end_header_id|>\n\n",
        "[/INST]",
        "<|assistant|>",
        "<|assistant|>\n",
    ];
    let begins = opened.iter().any(|end| prompt.ends_with(end));
    if begins && thinks {
        prompt.push_str("<think>\n\n</think>\n\n");
    } else if begins && template.contains("[THINK]") {
        // Mistral (Magistral, Ministral): eigene Marken, ohne Leerzeilen
        prompt.push_str("[THINK][/THINK]");
    }
    prompt
}

/// Test-Engine: braucht kein Modell, antwortet deterministisch. Dient Tests, CI und dem Prüfen der Schnittstelle.
pub struct Mock {
    pub n_ctx: u32,
    /// So lange braucht ein Wort (`mock:slow`: 100 ms – Abbruch und Absturz mitten in der Antwort)
    pub word_time: std::time::Duration,
    /// So lange braucht das Einlesen eines Prompt-Worts (`mock:read`: 100 ms); davor fragt es wie die
    /// echten Rechenkerne mit einem leeren Stück, ob noch jemand wartet (OFFEN-PLAN 7.35 c)
    pub read_time: std::time::Duration,
    /// JSON-Antworten als `{"say":…}` (`mock:say`, 100 ms je Wort): der Helfer am echten Dienst
    pub says: bool,
}

impl Mock {
    /// Liest `words` Wörter des Prompts ein; `false`: niemand wartet mehr.
    fn read(&self, words: u32, sink: &mut dyn FnMut(&str) -> bool) -> bool {
        if self.read_time.is_zero() {
            return true;
        }
        (0..words).all(|_| {
            let wanted = sink("");
            if wanted {
                std::thread::sleep(self.read_time);
            }
            wanted
        })
    }

    /// Was geantwortet wird: die Frage zurück, in der erbetenen Form.
    fn reply(&self, user: &str, json: bool) -> String {
        match (json, self.says) {
            // die Form, in der ein Modell dem Helfer antwortet
            (true, true) => serde_json::json!({"say": format!("echo: {user}")}).to_string(),
            (true, false) => serde_json::json!({"answer": format!("echo: {user}")}).to_string(),
            (false, _) => format!("echo: {user}"),
        }
    }
}

impl Session for Mock {
    fn info(&self) -> ModelInfo {
        ModelInfo {
            id: "mock".into(),
            path: "mock:".into(),
            engine: "mock".into(),
            n_ctx: self.n_ctx,
            n_params: 0,
            bytes: 0,
            threads: 1,
            load_ms: 0.0,
        }
    }

    fn chat_prompt(&self, msgs: &[Msg], _json_only: bool) -> Result<String, String> {
        Ok(chatml(msgs))
    }

    fn vision(&self) -> bool {
        true
    }

    /// Test: meldet, welche Bilder angekommen sind (Größe aus dem Dateikopf), ohne zu „sehen"
    fn generate_mm(
        &mut self,
        prompt: &str,
        images: &[String],
        p: &GenParams,
        sink: &mut dyn FnMut(&str) -> bool,
    ) -> Result<Stats, String> {
        if prompt.matches(MEDIA_MARKER).count() != images.len() {
            return Err("image markers do not match images".into());
        }
        let mut seen = Vec::new();
        for i in images {
            let b = std::fs::read(i).map_err(|e| format!("{i}: {e}"))?;
            seen.push(format!("{} bytes", b.len()));
        }
        let text = format!("mock saw {} image(s): {}", images.len(), seen.join(", "));
        let text = if p.grammar.is_some() {
            serde_json::json!({"answer": text}).to_string()
        } else {
            text
        };
        sink(&text);
        Ok(Stats {
            prompt_tokens: 1,
            completion_tokens: 1,
            finish: "stop".into(),
            ..Default::default()
        })
    }

    fn generate(
        &mut self,
        prompt: &str,
        p: &GenParams,
        sink: &mut dyn FnMut(&str) -> bool,
    ) -> Result<Stats, String> {
        let t0 = std::time::Instant::now();
        // letzte Nutzerzeile finden
        let user = prompt
            .rsplit("<|im_start|>user\n")
            .next()
            .and_then(|r| r.split("<|im_end|>").next())
            .unwrap_or(prompt)
            .trim()
            .to_string();
        let text = self.reply(&user, p.grammar.is_some());
        let mut f = StopFilter::new(&p.stop);
        let mut st = Stats {
            prompt_tokens: prompt.split_whitespace().count() as u32,
            ..Default::default()
        };
        if !self.read(st.prompt_tokens, sink) {
            st.finish = "cancelled".into();
            return Ok(st);
        }
        st.finish = "length".into();
        for (i, ch) in text.split_inclusive(' ').enumerate() {
            if i as u32 >= p.max_tokens {
                break;
            }
            std::thread::sleep(self.word_time);
            st.completion_tokens += 1;
            let (r, stop) = f.push(ch.as_bytes());
            if !r.is_empty() && !sink(&r) {
                break;
            }
            if stop {
                st.finish = "stop".into();
                break;
            }
        }
        if st.finish != "stop"
            && (st.completion_tokens as usize) >= text.split_inclusive(' ').count()
        {
            st.finish = "stop".into();
        }
        let r = f.finish();
        if !r.is_empty() {
            sink(&r);
        }
        st.gen_ms = t0.elapsed().as_secs_f64() * 1000.0;
        Ok(st)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 5.1e: je Bauart der Vorlage der leere Denk-Block, wo er hingehört – und nirgends sonst.
    #[test]
    fn nachdenken_wird_nach_der_vorlage_des_modells_abgeschaltet() {
        let empty = "<think>\n\n</think>\n\n";
        let ask = "<|im_start|>user\nhi<|im_end|>\n<|im_start|>assistant\n";
        let off = |p: &str, t: &str, a: &str| without_thinking(p.to_owned(), t, a);
        // Qwen3 (mit Vorlage, und ohne eine nach der Bauart), GLM und andere mit ChatML-Vorlage
        assert_eq!(
            off(ask, "{{'<think>'}}", "qwen35moe"),
            format!("{ask}{empty}")
        );
        assert_eq!(off(ask, "", "qwen3"), format!("{ask}{empty}"));
        assert_eq!(off(ask, "… <think> …", "smollm3"), format!("{ask}{empty}"));
        // DeepSeek-R1 und Abkömmlinge (auch mit der Bauart llama oder qwen2)
        let r1 = "<｜User｜>hi<｜Assistant｜>";
        assert_eq!(off(r1, "<think>", "deepseek2"), format!("{r1}{empty}"));
        // GLM: eigene Rollenmarke, mit und ohne Zeilenende
        for glm in [
            "[gMASK]<sop><|user|>\nhi<|assistant|>",
            "<|user|>\nhi<|assistant|>\n",
        ] {
            assert_eq!(off(glm, "<think>", "glm4moe"), format!("{glm}{empty}"));
        }
        // Mistral: eigene Marken; schon geschlossen bleibt
        let mistral = "<s>[INST]hi[/INST]";
        let quiet = format!("{mistral}[THINK][/THINK]");
        assert_eq!(off(mistral, "[THINK]", "mistral3"), quiet);
        assert_eq!(off(&quiet, "[THINK]", "mistral3"), quiet);
        // die Vorlage öffnet den Block schon (QwQ, neuere R1): nur schließen
        let open = format!("{ask}<think>\n");
        assert_eq!(off(&open, "<think>", "qwen2"), format!("{ask}{empty}"));
        // schon geschlossen
        let shut = format!("{ask}{empty}");
        assert_eq!(off(&shut, "<think>", "smollm3"), shut);
        // gpt-oss: der Antwortkanal
        let harmony = "<|start|>user<|message|>hi<|end|><|start|>assistant";
        let answer = format!("{harmony}<|channel|>final<|message|>");
        assert_eq!(off(harmony, "<|channel|>analysis", "gpt-oss"), answer);
        // ohne Denkphase: unverändert
        for (prompt, template, arch) in [
            (ask, "{{ messages }}", "qwen2"),
            (ask, "", "llama"),
            ("<s>[INST]hi[/INST]", "[INST]", "llama"),
            ("<start_of_turn>model\n", "<start_of_turn>", "gemma3"),
        ] {
            assert_eq!(off(prompt, template, arch), prompt, "{arch}");
        }
    }

    fn run(stops: &[&str], pieces: &[&[u8]]) -> (String, bool) {
        let mut f = StopFilter::new(&stops.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let mut out = String::new();
        for p in pieces {
            let (r, s) = f.push(p);
            out.push_str(&r);
            if s {
                return (out, true);
            }
        }
        out.push_str(&f.finish());
        (out, false)
    }

    #[test]
    fn stop_word_across_tokens() {
        let (o, s) = run(&["</end>"], &[b"Hallo ", b"Welt</", b"end> rest"]);
        assert_eq!(o, "Hallo Welt");
        assert!(s);
    }

    #[test]
    fn utf8_split_arabic() {
        let a = "مرحبا".as_bytes();
        let (o, _) = run(&[], &[&a[..1], &a[1..5], &a[5..]]);
        assert_eq!(o, "مرحبا");
    }

    #[test]
    fn no_stop_passes_all() {
        let (o, s) = run(&["XYZ"], &[b"ab", b"XY", b"c"]);
        assert_eq!(o, "abXYc");
        assert!(!s);
    }

    #[test]
    fn mock_json() {
        let mut m = Mock {
            n_ctx: 512,
            word_time: std::time::Duration::ZERO,
            read_time: std::time::Duration::ZERO,
            says: false,
        };
        let pr = m
            .chat_prompt(
                &[Msg {
                    role: "user".into(),
                    content: "hi".into(),
                    images: vec![],
                }],
                true,
            )
            .unwrap();
        let mut out = String::new();
        let p = GenParams {
            grammar: Some(JSON_GBNF.into()),
            ..Default::default()
        };
        m.generate(&pr, &p, &mut |s| {
            out.push_str(s);
            true
        })
        .unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["answer"], "echo: hi");
    }
}
