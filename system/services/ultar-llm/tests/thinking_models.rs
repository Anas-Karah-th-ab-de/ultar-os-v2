//! OFFEN-PLAN 5.1e: Modelle, die laut denken und kein Qwen sind, durch das echte llama.cpp. Eine
//! Modelldatei dieser Familien ist Gigabyte groß; hier baut der Test je Familie eine winzige: ihre
//! Steuerzeichen im Vokabular, eine Chat-Vorlage mit den Stellen, an denen llama.cpp sie erkennt,
//! und Gewichte, mit denen auf jedes Token ein bestimmtes folgt. So zeigt sich, was eine Attrappe
//! nicht zeigt: Steuerzeichen, die der Rechenkern sonst verschluckt, das Ende der Antwort, und
//! dass die vorgegebene leere Denkphase als Steuerzeichen ankommt und nicht als Buchstaben.
#![cfg(feature = "llama")]

use std::collections::BTreeSet;
use std::path::PathBuf;
use ultar_llm::config::Config;
use ultar_llm::engine::{GenParams, Msg, Session, JSON_GBNF};
use ultar_llm::platform;

/// Was das Modell denkt und was es antwortet.
const THOUGHT: &str = "Hm";
const ANSWER: &str = "Vier.";

/// Wie eine Familie spricht: Auf das erste Token jedes Paars folgt das zweite.
struct Family {
    name: &'static str,
    template: &'static str,
    /// Steuerzeichen (in der Datei als solche vermerkt).
    marks: &'static [&'static str],
    /// Wörter, die auch im Prompt ein Token sind.
    words: &'static [&'static str],
    follows: &'static [(&'static str, &'static str)],
    /// Auf `.0` folgt `.2` statt des üblichen, sobald `.1` schon da stand.
    later: &'static [(&'static str, &'static str, &'static str)],
}

const FAMILIES: [Family; 5] = [
    Family {
        name: "mistral",
        template: "[SYSTEM_PROMPT]{{ s }}[/SYSTEM_PROMPT][INST]{{ u }}[/INST][THINK][/THINK]",
        marks: &[
            "[SYSTEM_PROMPT]",
            "[/SYSTEM_PROMPT]",
            "[INST]",
            "[/INST]",
            "[THINK]",
            "[/THINK]",
            "</s>",
        ],
        words: &[],
        follows: &[
            ("[/INST]", "[THINK]"),
            ("[THINK]", THOUGHT),
            (THOUGHT, "[/THINK]"),
            ("[/THINK]", ANSWER),
            (ANSWER, "</s>"),
        ],
        later: &[],
    },
    Family {
        name: "gpt-oss",
        template: "<|start|>{{ role }}<|channel|>analysis<|message|>{{ text }}<|end|>",
        marks: &[
            "<|start|>",
            "<|end|>",
            "<|message|>",
            "<|channel|>",
            "<|call|>",
            "<|return|>",
        ],
        words: &["assistant", "analysis", "final"],
        follows: &[
            ("assistant", "<|channel|>"),
            ("<|channel|>", "analysis"),
            ("analysis", "<|message|>"),
            ("<|message|>", THOUGHT),
            (THOUGHT, "<|end|>"),
            ("<|end|>", "<|start|>"),
            ("<|start|>", "assistant"),
            ("final", "<|message|>"),
            (ANSWER, "<|return|>"),
        ],
        later: &[
            ("<|channel|>", "analysis", "final"),
            ("<|message|>", "final", ANSWER),
        ],
    },
    Family {
        name: "gemma4",
        template: "<|turn>{{ role }}\n{{ text }}<turn|>\n<|channel>thought\n<channel|>",
        marks: &["<|turn>", "<|channel>", "<channel|>", "<eos>", "<turn|>"],
        words: &["thought"],
        follows: &[
            ("\n", "<|channel>"),
            ("<|channel>", "thought"),
            ("thought", "\n"),
            (THOUGHT, "<channel|>"),
            ("<channel|>", ANSWER),
            (ANSWER, "<turn|>"),
        ],
        later: &[("\n", "thought", THOUGHT)],
    },
    Family {
        name: "cohere",
        template: "<|START_OF_TURN_TOKEN|><|USER_TOKEN|>{{ user }}<|END_OF_TURN_TOKEN|>\
                   <|START_OF_TURN_TOKEN|><|CHATBOT_TOKEN|><|START_THINKING|>\
                   <|END_THINKING|><|START_RESPONSE|><|END_RESPONSE|>",
        marks: &[
            "<|START_OF_TURN_TOKEN|>",
            "<|SYSTEM_TOKEN|>",
            "<|USER_TOKEN|>",
            "<|CHATBOT_TOKEN|>",
            "<|START_THINKING|>",
            "<|END_THINKING|>",
            "<|START_RESPONSE|>",
            "<|END_RESPONSE|>",
            "<|END_OF_TURN_TOKEN|>",
        ],
        words: &[],
        follows: &[
            ("<|CHATBOT_TOKEN|>", "<|START_THINKING|>"),
            ("<|START_THINKING|>", THOUGHT),
            (THOUGHT, "<|END_THINKING|>"),
            ("<|END_THINKING|>", "<|START_RESPONSE|>"),
            ("<|START_RESPONSE|>", ANSWER),
            (ANSWER, "<|END_RESPONSE|>"),
            ("<|END_RESPONSE|>", "<|END_OF_TURN_TOKEN|>"),
        ],
        later: &[],
    },
    Family {
        name: "deepseek",
        template: "<｜User｜>{{ user }}<｜Assistant｜><think>\n</think><｜end▁of▁sentence｜>",
        marks: &[
            "<｜User｜>",
            "<｜Assistant｜>",
            "<think>",
            "</think>",
            "<｜end▁of▁sentence｜>",
        ],
        words: &[],
        follows: &[
            ("<｜Assistant｜>", "<think>"),
            ("<think>", THOUGHT),
            (THOUGHT, "</think>"),
            ("</think>", ANSWER),
            ("\n", ANSWER),
            (ANSWER, "<｜end▁of▁sentence｜>"),
        ],
        later: &[],
    },
];

/// Die Schreibweise von GPT-2: jedes Byte ein druckbares Zeichen.
fn letter(byte: u8) -> char {
    let plain = |b: u8| matches!(b, b'!'..=b'~' | 0xA1..=0xAC | 0xAE..=0xFF);
    if plain(byte) {
        return char::from(byte);
    }
    let before = (0..byte).filter(|b| !plain(*b)).count() as u32;
    char::from_u32(256 + before).unwrap()
}

/// Eine Modelldatei im Format GGUF 3.
#[derive(Default)]
struct File {
    keys: Vec<u8>,
    key_count: u64,
    tensors: Vec<u8>,
    tensor_count: u64,
    data: Vec<u8>,
}

/// Arten der Einträge und der Token.
const NUMBER: u32 = 4;
const SIGNED: u32 = 5;
const FLOAT: u32 = 6;
const TEXT: u32 = 8;
const LIST: u32 = 9;
const NORMAL: i32 = 1;
const CONTROL: i32 = 3;

fn text(out: &mut Vec<u8>, text: &str) {
    out.extend((text.len() as u64).to_le_bytes());
    out.extend(text.as_bytes());
}

impl File {
    fn key(&mut self, name: &str, kind: u32) -> &mut Vec<u8> {
        self.key_count += 1;
        text(&mut self.keys, name);
        self.keys.extend(kind.to_le_bytes());
        &mut self.keys
    }

    fn number(&mut self, name: &str, value: u32) {
        self.key(name, NUMBER).extend(value.to_le_bytes());
    }

    fn texts(&mut self, name: &str, values: &[String]) {
        let out = self.key(name, LIST);
        out.extend(TEXT.to_le_bytes());
        out.extend((values.len() as u64).to_le_bytes());
        values.iter().for_each(|v| text(out, v));
    }

    /// Eine Matrix aus `rows` Zeilen zu `width` Werten; nur `set` ist nicht 0.
    fn matrix(&mut self, name: &str, width: usize, rows: usize, set: &[(usize, usize, f32)]) {
        let mut values = vec![0f32; width * rows];
        for (row, column, value) in set {
            values[row * width + column] = *value;
        }
        self.tensor(name, &[width, rows], &values);
    }

    fn tensor(&mut self, name: &str, shape: &[usize], values: &[f32]) {
        self.data.resize(self.data.len().next_multiple_of(32), 0);
        self.tensor_count += 1;
        text(&mut self.tensors, name);
        self.tensors.extend((shape.len() as u32).to_le_bytes());
        for n in shape {
            self.tensors.extend((*n as u64).to_le_bytes());
        }
        // (Art 0: f32)
        self.tensors.extend(0u32.to_le_bytes());
        self.tensors.extend((self.data.len() as u64).to_le_bytes());
        self.data
            .extend(values.iter().flat_map(|v| v.to_le_bytes()));
    }

    fn bytes(self) -> Vec<u8> {
        let mut out = b"GGUF".to_vec();
        out.extend(3u32.to_le_bytes());
        out.extend(self.tensor_count.to_le_bytes());
        out.extend(self.key_count.to_le_bytes());
        out.extend(self.keys);
        out.extend(self.tensors);
        out.resize(out.len().next_multiple_of(32), 0);
        out.extend(self.data);
        out
    }
}

/// Das Vokabular: die Bytes, die Wörter mit ihren Anfängen, was es sagt, die Steuerzeichen.
struct Words {
    tokens: Vec<String>,
    kinds: Vec<i32>,
    merges: Vec<String>,
}

impl Words {
    fn of(f: &Family) -> Words {
        let mut tokens: Vec<String> = (0..=u8::MAX).map(|b| letter(b).to_string()).collect();
        let mut merges = Vec::new();
        for word in f.words {
            for end in 2..=word.len() {
                if !tokens.contains(&word[..end].to_owned()) {
                    tokens.push(word[..end].to_owned());
                    merges.push(format!("{} {}", &word[..end - 1], &word[end - 1..end]));
                }
            }
        }
        tokens.extend([THOUGHT.to_owned(), ANSWER.to_owned()]);
        let mut kinds = vec![NORMAL; tokens.len()];
        tokens.extend(f.marks.iter().map(|m| (*m).to_owned()));
        kinds.resize(tokens.len(), CONTROL);
        Words {
            tokens,
            kinds,
            merges,
        }
    }

    fn id(&self, name: &str) -> usize {
        let line = letter(b'\n').to_string();
        let name = if name == "\n" { &line } else { name };
        let at = self.tokens.iter().position(|t| t == name);
        at.unwrap_or_else(|| panic!("{name} fehlt"))
    }

    fn write(&self, file: &mut File, end: &str) {
        text(file.key("tokenizer.ggml.model", TEXT), "gpt2");
        text(file.key("tokenizer.ggml.pre", TEXT), "default");
        file.texts("tokenizer.ggml.tokens", &self.tokens);
        file.texts("tokenizer.ggml.merges", &self.merges);
        let out = file.key("tokenizer.ggml.token_type", LIST);
        out.extend(SIGNED.to_le_bytes());
        out.extend((self.kinds.len() as u64).to_le_bytes());
        out.extend(self.kinds.iter().flat_map(|k| k.to_le_bytes()));
        file.number("tokenizer.ggml.eos_token_id", self.id(end) as u32);
    }
}

/// Die Modelldatei: ein Block, dessen einziger Kopf den Mittelwert über alles bisherige bildet und
/// so meldet, ob ein Token schon da stand; die Ausgabe liest daraus und aus dem letzten Token.
fn model(f: &Family) -> Vec<u8> {
    let words = Words::of(f);
    let count = words.tokens.len();
    let id = |name: &str| words.id(name);
    let width = (count + f.later.len()).next_multiple_of(2);
    let eps = 1e-5f32;
    let mut file = File::default();
    text(file.key("general.architecture", TEXT), "llama");
    text(file.key("tokenizer.chat_template", TEXT), f.template);
    file.number("llama.context_length", 512);
    file.number("llama.embedding_length", width as u32);
    file.number("llama.block_count", 1);
    file.number("llama.feed_forward_length", 2);
    file.number("llama.attention.head_count", 1);
    let floor = file.key("llama.attention.layer_norm_rms_epsilon", FLOAT);
    floor.extend(eps.to_le_bytes());
    words.write(&mut file, f.marks.last().unwrap());

    let one: Vec<_> = (0..count).map(|t| (t, t, 1.0)).collect();
    file.matrix("token_embd.weight", width, count, &one);
    // stand das Token unter n bisherigen einmal, meldet der Mittelwert 12/n: zwischen 13 und 100
    // Token deutlich über 0,1 und unter 1
    let seen = 12.0 * (1.0 / width as f32 + eps).sqrt();
    let flags = || f.later.iter().enumerate().map(|(i, l)| (count + i, l));
    let value: Vec<_> = flags().map(|(at, l)| (at, id(l.1), seen)).collect();
    let keep: Vec<_> = flags().map(|(at, _)| (at, at, 1.0)).collect();
    file.matrix("blk.0.attn_q.weight", width, width, &[]);
    file.matrix("blk.0.attn_k.weight", width, width, &[]);
    file.matrix("blk.0.attn_v.weight", width, width, &value);
    file.matrix("blk.0.attn_output.weight", width, width, &keep);
    file.matrix("blk.0.ffn_gate.weight", width, 2, &[]);
    file.matrix("blk.0.ffn_up.weight", width, 2, &[]);
    file.matrix("blk.0.ffn_down.weight", 2, width, &[]);
    for name in ["blk.0.attn_norm", "blk.0.ffn_norm", "output_norm"] {
        file.tensor(&format!("{name}.weight"), &[width], &vec![1.0; width]);
    }
    let follows = f.follows.iter();
    let mut next: Vec<_> = follows.map(|(a, b)| (id(b), id(a), 1.0)).collect();
    for (at, (after, _, then)) in flags() {
        next.extend([(id(then), id(after), 0.9), (id(then), at, 1.0)]);
    }
    file.matrix("output.weight", width, count, &next);
    file.bytes()
}

struct Loaded {
    file: PathBuf,
    session: Box<dyn Session>,
}

impl Drop for Loaded {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

fn load(f: &Family, test: &str) -> Loaded {
    let name = format!("ultar-{test}-{}-{}.gguf", f.name, std::process::id());
    let file = std::env::temp_dir().join(name);
    std::fs::write(&file, model(f)).unwrap();
    let config = Config {
        threads: 2,
        threads_batch: 2,
        ctx: 512,
        gpu_layers: 0,
        ..Config::defaults(&platform::detect())
    };
    let session = ultar_llm::llama::open(&config, f.name, file.to_str().unwrap());
    let session = session.unwrap_or_else(|e| panic!("{}: {e}", f.name));
    Loaded { file, session }
}

/// Der Text und wie viele Token er kostete; `chat` falsch: alles, was das Modell schreibt.
fn said(s: &mut dyn Session, prompt: &str, chat: bool) -> (String, u32) {
    let p = GenParams {
        max_tokens: 40,
        temperature: 0.0,
        repeat_penalty: 1.0,
        chat,
        ..GenParams::default()
    };
    let mut text = String::new();
    let mut take = |piece: &str| {
        text.push_str(piece);
        true
    };
    let stats = s.generate(prompt, &p, &mut take).unwrap();
    assert_eq!(stats.finish, "stop", "{prompt}: {text}");
    (text, stats.completion_tokens)
}

#[test]
fn thoughts_of_every_family_stay_out_of_the_answer_and_can_be_left_out() {
    let asked = [Msg::text("user", "2 + 2?")];
    for f in &FAMILIES {
        let mut loaded = load(f, "denkt");
        let s = loaded.session.as_mut();
        // es denkt laut, und nur die Antwort kommt an
        let prompt = s.chat_prompt(&asked, false).unwrap();
        let (raw, _) = said(s, &prompt, false);
        assert!(raw.contains(THOUGHT), "{}: {prompt:?} {raw:?}", f.name);
        let (answer, slow) = said(s, &prompt, true);
        assert_eq!(answer, ANSWER, "{}: {prompt:?} {raw:?}", f.name);
        // ohne Denkphase gefragt: es denkt gar nicht erst
        let at_once = s.chat_prompt(&asked, true).unwrap();
        let (raw, _) = said(s, &at_once, false);
        assert!(!raw.contains(THOUGHT), "{}: {at_once:?} {raw:?}", f.name);
        let (answer, fast) = said(s, &at_once, true);
        assert_eq!(answer, ANSWER, "{}: {at_once:?} {raw:?}", f.name);
        assert!(fast < slow, "{}: {fast} statt {slow} Token", f.name);
    }
}

/// Ein kleines Modell meint `"args":{}`, schreibt `{"` und dann `}}` (Qwen3 1.7B, 25.12.2026: Es redete im Schlüssel
/// weiter, bis der Platz der Antwort voll war). Dort steht jetzt keine Klammer: Es nimmt, was ihm als Nächstes
/// einfällt, und das Objekt geht zu Ende.
#[test]
fn a_key_takes_no_bracket_and_the_object_ends() {
    const OPEN: &str = r#"{"tool":"tasks","args":{""#;
    const REST: &str = r#"":""}}"#;
    let family = Family {
        name: "schluessel",
        template: FAMILIES[0].template,
        marks: FAMILIES[0].marks,
        words: &[OPEN, "}}", REST],
        follows: &[
            ("[/INST]", OPEN),
            (OPEN, "}}"),
            ("}}", "}}"),
            (REST, "</s>"),
        ],
        // (der zweite Einfall: `</s>` stand nie davor)
        later: &[(OPEN, "</s>", REST)],
    };
    let mut loaded = load(&family, "json");
    let s = loaded.session.as_mut();
    let prompt = s.chat_prompt(&[Msg::text("user", "?")], false).unwrap();
    let p = GenParams {
        max_tokens: 40,
        temperature: 0.0,
        repeat_penalty: 1.0,
        grammar: Some(JSON_GBNF.to_owned()),
        ..GenParams::default()
    };
    let mut text = String::new();
    let mut take = |piece: &str| {
        text.push_str(piece);
        true
    };
    let stats = s.generate(&prompt, &p, &mut take).unwrap();
    assert_eq!(
        (stats.finish.as_str(), text),
        ("stop", format!("{OPEN}{REST}"))
    );
}

/// Gemma 4 steht nicht in der Liste der Vorlagen von llama.cpp: Ohne eigene Regel bekam es ein
/// Gespräch in der Schreibweise von Qwen (`<|im_start|>`), für Gemma nur Buchstaben.
#[test]
fn every_family_gets_the_conversation_in_its_own_marks() {
    let talk = [
        Msg::text("system", "Kurz."),
        Msg::text("user", "2 + 2?"),
        Msg::text("assistant", "Es sind vier"),
        Msg::text("user", "Und 3?"),
    ];
    for f in &FAMILIES {
        let loaded = load(f, "redet");
        let prompt = loaded.session.chat_prompt(&talk, false).unwrap();
        assert!(!prompt.contains("<|im_start|>"), "{}: {prompt}", f.name);
        let marks: BTreeSet<&str> = f.marks.iter().copied().collect();
        let used = marks.iter().filter(|m| prompt.contains(**m)).count();
        assert!(used >= 2, "{}: {prompt}", f.name);
        let places: Vec<_> = talk.iter().map(|m| prompt.find(&m.content)).collect();
        assert!(places.iter().all(Option::is_some), "{}: {prompt}", f.name);
        assert!(places.is_sorted(), "{}: {prompt}", f.name);
    }
}
