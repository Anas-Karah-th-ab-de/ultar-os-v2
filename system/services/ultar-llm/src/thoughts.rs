//! Das laute Denken eines Modells (OFFEN-PLAN 5.1e). Viele Modelle schreiben vor der Antwort auf,
//! was sie überlegen; mit welchen Marken, steht in ihrer eigenen Chat-Vorlage
//! (`tokenizer.chat_template`), nicht in ihrem Namen. [`without_thinking`] gibt die Denkphase leer
//! vor, damit ein Modell sofort antwortet. [`Thoughts`] hält sie aus der Antwort heraus, wenn es
//! doch laut denkt. Die Marken je Familie sind die, an denen das mitgelieferte llama.cpp sie
//! erkennt (0.1.161: `common/parsers/*.cpp`, `common/chat-diff-analyzer.cpp`), die Anfänge der
//! Antwort die seiner eingebauten Vorlagen (`src/llama-chat.cpp`).

/// Wie die Modelle einer Familie laut denken.
#[derive(Debug, PartialEq, Eq)]
struct Way {
    /// Steht das in der Chat-Vorlage, denkt das Modell so.
    sign: &'static str,
    /// Was nicht zur Antwort gehört: von der ersten Marke bis zur zweiten.
    thoughts: &'static [(&'static str, &'static str)],
    /// Marken um die Antwort selbst.
    around: &'static [&'static str],
    /// Die leere Denkphase; "": wie die Vorlage des Modells sie schreibt ([`written_empty`]).
    empty: &'static str,
}

/// Familien mit eigenen Marken; alle übrigen denken zwischen `<think>` und `</think>`.
const WAYS: &[Way] = &[
    // gpt-oss (Harmony): ein Kanal je Nachricht, die Antwort steht im Kanal `final`
    Way {
        sign: "<|channel|>",
        thoughts: &[
            ("<|channel|>analysis", "<|end|>"),
            ("<|channel|>commentary", "<|end|>"),
            ("<|channel|>final", "<|message|>"),
        ],
        around: &["<|start|>assistant", "<|end|>"],
        empty: "<|channel|>final<|message|>",
    },
    // Mistral (Magistral, Ministral)
    Way {
        sign: "[THINK]",
        thoughts: &[("[THINK]", "[/THINK]")],
        around: &[],
        empty: "[THINK][/THINK]",
    },
    // Gemma 4
    Way {
        sign: "<|channel>",
        thoughts: &[("<|channel>thought", "<channel|>")],
        around: &[],
        empty: "<|channel>thought\n<channel|>",
    },
    // Cohere (Command A, Command R7B, North)
    Way {
        sign: "<|START_THINKING|>",
        thoughts: &[("<|START_THINKING|>", "<|END_THINKING|>")],
        around: &[
            "<|START_RESPONSE|>",
            "<|END_RESPONSE|>",
            "<|START_TEXT|>",
            "<|END_TEXT|>",
        ],
        empty: "<|START_THINKING|><|END_THINKING|>",
    },
    // Solar Open: Denken und Antwort sind zwei Nachrichten
    Way {
        sign: "<|begin|>assistant<|think|>",
        thoughts: &[("<|think|>", "<|end|>")],
        around: &["<|begin|>assistant", "<|content|>", "<|end|>"],
        empty: "<|think|><|end|><|begin|>assistant<|content|>",
    },
    // Seed-OSS
    Way {
        sign: "<seed:think>",
        thoughts: &[("<seed:think>", "</seed:think>")],
        around: &[],
        empty: "<seed:think></seed:think>",
    },
    // MiniMax M3
    Way {
        sign: "<mm:think>",
        thoughts: &[("<mm:think>", "</mm:think>")],
        around: &[],
        empty: "<mm:think></mm:think>",
    },
    // Qwen, DeepSeek, GLM, SmolLM3, Kimi K2, Nemotron, LFM2, EXAONE …; Hunyuan und Granite
    // setzen auch die Antwort zwischen Marken
    THINK,
];

const THINK: Way = Way {
    sign: "<think>",
    thoughts: &[("<think>", "</think>")],
    around: &["<answer>", "</answer>", "<response>", "</response>"],
    empty: "",
};

/// Womit die Antwort beginnt: die Enden der Prompts, die eine Chat-Vorlage baut.
const BEGINS: &[&str] = &[
    "assistant\n",
    "assistant<|im_sep|>",
    "assistant<|im_middle|>",
    "assistant<|end_header_id|>\n\n",
    "assistant<|header_end|>\n\n",
    "assistant<|role_end|>",
    "Assistant｜>",
    "<|assistant|>",
    "<|assistant|>\n",
    "[|assistant|]",
    "[/INST]",
    "<|CHATBOT_TOKEN|>",
    "<|start|>assistant",
    "<|begin|>assistant",
    "<role>ASSISTANT</role>",
    "<|turn>model\n",
];

/// Wie das Modell laut denkt, nach seiner Chat-Vorlage; `arch` zählt nur, wenn die Datei keine hat.
/// `None`: Es denkt nicht laut.
fn way_of(template: &str, arch: &str) -> Option<&'static Way> {
    if template.is_empty() {
        return arch.starts_with("qwen3").then_some(&THINK);
    }
    WAYS.iter().find(|way| template.contains(way.sign))
}

/// Der Prompt, nach dem das Modell sofort antwortet statt erst laut zu denken (Antwort als JSON,
/// `/no_think`, `enable_thinking: false`): Die Denkphase wird leer vorgegeben, wie es die Vorlagen
/// ohne Denkphase selbst tun. Ein Modell, das nicht laut denkt, bekommt den Prompt unverändert.
pub fn without_thinking(mut prompt: String, template: &str, arch: &str) -> String {
    let Some(way) = way_of(template, arch) else {
        return prompt;
    };
    let end = prompt.trim_end();
    let ends = |mark: &str| end.ends_with(mark);
    // schon geschlossen: die Vorlage gibt die leere Denkphase selbst vor
    if way.thoughts.iter().any(|(_, close)| ends(close)) {
        return prompt;
    }
    // die Vorlage öffnet sie am Ende (DeepSeek-R1, QwQ): nur schließen
    if let Some((_, close)) = way.thoughts.iter().find(|(open, _)| ends(open)) {
        let gap = if way.empty.is_empty() { "\n\n" } else { "" };
        let len = end.len();
        prompt.truncate(len);
        prompt.push_str(&format!("{gap}{close}{gap}"));
        return prompt;
    }
    // nur am Anfang der Antwort, nie mitten in einem Text
    if BEGINS.iter().any(|begin| prompt.ends_with(begin)) {
        match way.empty {
            "" => prompt.push_str(&written_empty(template)),
            empty => prompt.push_str(empty),
        }
    }
    prompt
}

/// Die leere Denkphase, wie die Vorlage selbst sie schreibt: `<think></think>` bei GLM, mit
/// Leerzeilen bei Qwen. Steht keine darin, die von Qwen: die meisten haben sie übernommen.
fn written_empty(template: &str) -> String {
    for (at, open) in template.rmatch_indices("<think>") {
        let (within, rest) = breaks(&template[at + open.len()..]);
        if let Some(rest) = rest.strip_prefix("</think>") {
            let after = breaks(rest).0;
            return format!(
                "<think>{}</think>{}",
                "\n".repeat(within),
                "\n".repeat(after)
            );
        }
    }
    "<think>\n\n</think>\n\n".to_owned()
}

/// Wie viele Zeilenenden `text` beginnen, echte und als `\n` geschriebene, und was danach steht.
fn breaks(mut text: &str) -> (usize, &str) {
    let mut count = 0;
    while let Some(rest) = text.strip_prefix('\n').or_else(|| text.strip_prefix("\\n")) {
        text = rest;
        count += 1;
    }
    (count, text)
}

/// Wo in dem, was das Modell schreibt, es weitergeht.
#[derive(Clone, Copy)]
enum At {
    /// Vor der Antwort, auch zwischen zwei Denkphasen.
    Before,
    /// Im lauten Denken, bis zu dieser Marke.
    Thinking(&'static str),
    /// In der Antwort.
    Answer,
}

/// Hält das laute Denken aus der Antwort heraus, Stück für Stück, wie das Modell schreibt. Nur vor
/// der Antwort: Steht `<think>` mitten in ihr (jemand fragt danach), bleibt es stehen.
pub struct Thoughts {
    way: &'static Way,
    /// Die Marken um die Antwort, die die Vorlage dieses Modells nennt.
    around: Vec<&'static str>,
    /// Die Denkphase war leer vorgegeben: Schreibt das Modell ihre Schlussmarke noch einmal, hat es
    /// bis dahin doch laut gedacht.
    close: Option<&'static str>,
    /// So viele Bytes der Antwort waren das ([`Self::late`]).
    late: usize,
    at: At,
    /// Noch nicht entschieden: vielleicht der Anfang einer Marke.
    held: String,
}

impl Thoughts {
    /// Für die Antwort auf `prompt`; hat die Vorlage die Denkphase schon geöffnet, beginnt sie dort.
    /// `None`: Das Modell denkt nicht laut.
    pub fn of(template: &str, arch: &str, prompt: &str) -> Option<Self> {
        let way = way_of(template, arch)?;
        let end = prompt.trim_end();
        let opened = way.thoughts.iter().find(|(open, _)| end.ends_with(open));
        let named = |mark: &&str| way.sign != THINK.sign || template.contains(*mark);
        // `</think>` schreibt ein Modell auch, wenn jemand danach fragt; die anderen Schlussmarken sind
        // Steuerzeichen und stehen in keinem Text
        let close = match way.thoughts {
            [(_, close)] if way.sign != THINK.sign && !way.around.contains(close) => Some(*close),
            _ => None,
        };
        Some(Self {
            way,
            around: way.around.iter().copied().filter(named).collect(),
            close: close.filter(|close| end.ends_with(close)),
            late: 0,
            at: opened.map_or(At::Before, |(_, close)| At::Thinking(close)),
            held: String::new(),
        })
    }

    /// So viele Bytes am Anfang der Antwort hat das Modell doch laut gedacht, obwohl die Denkphase leer
    /// vorgegeben war. Wer die Antwort am Stück weitergibt, lässt sie weg.
    pub fn late(&self) -> usize {
        self.late
    }

    /// Gehört dieses Steuerzeichen zu den Marken der Familie? Rechenkerne lassen Steuerzeichen
    /// sonst weg, und ohne die Marken liefe das Denken in die Antwort über.
    pub fn names(&self, token: &str) -> bool {
        let pairs = self.way.thoughts.iter();
        let mut marks = pairs.flat_map(|(open, close)| [open, close]);
        let named = |mark: &&str| mark.contains(token);
        !token.is_empty() && (marks.any(|m| named(m)) || self.around.iter().any(named))
    }

    /// Ein weiteres Stück; was davon sicher zur Antwort gehört, kommt an `answer`.
    pub fn push(&mut self, piece: &str, answer: &mut String) {
        self.held.push_str(piece);
        while self.step(answer) {}
    }

    /// Das Modell ist fertig: Was zurückgehalten war und keine Marke wurde, gehört zur Antwort.
    pub fn finish(&mut self, answer: &mut String) {
        let rest = std::mem::take(&mut self.held);
        if !matches!(self.at, At::Thinking(_)) {
            answer.push_str(&rest);
        }
    }

    /// Einen Schritt weiter in `held`; `false`: Dafür fehlt noch Text.
    fn step(&mut self, answer: &mut String) -> bool {
        match self.at {
            At::Before => self.before(),
            At::Thinking(close) => {
                let Some(at) = self.held.find(close) else {
                    let sure = self.held.len() - begun(&self.held, &[close]);
                    self.held.drain(..sure);
                    return false;
                };
                self.held.drain(..at + close.len());
                self.at = At::Before;
                true
            }
            At::Answer => {
                let marks: Vec<&str> = self.around.iter().copied().chain(self.close).collect();
                let first = marks.iter().filter_map(|m| Some((self.held.find(m)?, *m)));
                if let Some((at, mark)) = first.min() {
                    answer.push_str(&self.held[..at]);
                    self.held.drain(..at + mark.len());
                    self.at = At::Before;
                    if self.close == Some(mark) {
                        self.close = None;
                        self.late = answer.len();
                    }
                    return true;
                }
                let sure = self.held.len() - begun(&self.held, &marks);
                answer.push_str(&self.held[..sure]);
                self.held.drain(..sure);
                false
            }
        }
    }

    /// Vor der Antwort: Leerraum und Marken gehören nicht zu ihr, alles andere ist ihr Anfang.
    fn before(&mut self) -> bool {
        let blank = self.held.len() - self.held.trim_start().len();
        self.held.drain(..blank);
        if self.held.is_empty() {
            return false;
        }
        let held = self.held.as_str();
        let thoughts = self.way.thoughts.iter();
        let len = if let Some((open, close)) = thoughts.clone().find(|t| held.starts_with(t.0)) {
            self.at = At::Thinking(close);
            open.len()
        } else if let Some(mark) = self.around.iter().find(|m| held.starts_with(**m)) {
            mark.len()
        } else {
            let mut marks = thoughts.map(|t| t.0).chain(self.around.iter().copied());
            if marks.any(|mark| mark.starts_with(held)) {
                return false;
            }
            self.at = At::Answer;
            0
        };
        self.held.drain(..len);
        true
    }
}

/// So viele Bytes am Ende von `text` könnten der Anfang einer der Marken sein.
fn begun(text: &str, marks: &[&str]) -> usize {
    let ends = text.char_indices().map(|(at, _)| &text[at..]);
    let mut open = ends.filter(|end| marks.iter().any(|mark| mark.starts_with(end)));
    open.next().map_or(0, str::len)
}

#[cfg(test)]
#[path = "thoughts_tests.rs"]
mod tests;
