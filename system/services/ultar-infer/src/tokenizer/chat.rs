//! Chat-Vorlagen: ChatML (Qwen3.5) und die Vorlage von Qwen4.

/// Chat-Nachricht fuer die ChatML-Vorlage
pub struct ChatMsg<'a> {
    pub role: &'a str,
    pub content: &'a str,
}

/// ChatML-Vorlage (Qwen): `<|im_start|>rolle\ninhalt<|im_end|>\n` je Nachricht, danach optional der
/// Antwortbeginn `<|im_start|>assistant\n` + `<think>\n` (Denkmodus) bzw. `<think>\n\n</think>\n\n` (ohne).
/// System-/Werkzeugteile der vollen Jinja-Vorlage sind nicht nachgebildet.
pub fn chatml(msgs: &[ChatMsg], add_generation_prompt: bool, enable_thinking: bool) -> String {
    let mut s = String::new();
    for m in msgs {
        s.push_str("<|im_start|>");
        s.push_str(m.role);
        s.push('\n');
        s.push_str(m.content);
        s.push_str("<|im_end|>\n");
    }
    if add_generation_prompt {
        s.push_str("<|im_start|>assistant\n");
        // wie die Vorlage in der GGUF (Qwen3.6): Denkblock offen bzw. leer geschlossen
        if enable_thinking {
            s.push_str("<think>\n");
        } else {
            s.push_str("<think>\n\n</think>\n\n");
        }
    }
    s
}

/// Chat-Vorlage von Qwen4 (wie die Jinja-Vorlage in der GGUF, ohne Werkzeuge): vorweg ein System-Block
/// mit der Denkstufe („off“ ohne Denkphase, sonst „high“), die Nachrichten, dann `<think>` offen bzw.
/// sofort geschlossen
pub fn chatml_qwen4(
    msgs: &[ChatMsg],
    add_generation_prompt: bool,
    enable_thinking: bool,
) -> String {
    let effort = if enable_thinking { "high" } else { "off" };
    let mut s = format!("<|im_start|>system\nReasoning effort is set to {effort}.<|im_end|>\n");
    for m in msgs {
        s.push_str("<|im_start|>");
        s.push_str(m.role);
        s.push('\n');
        s.push_str(m.content);
        s.push_str("<|im_end|>\n");
    }
    if add_generation_prompt {
        s.push_str("<|im_start|>assistant\n<think>");
        if !enable_thinking {
            s.push_str("</think>");
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qwen4_vorlage_ohne_denkphase() {
        let m = [ChatMsg {
            role: "user",
            content: "hi",
        }];
        assert_eq!(
            chatml_qwen4(&m, true, false),
            "<|im_start|>system\nReasoning effort is set to off.<|im_end|>\n\
             <|im_start|>user\nhi<|im_end|>\n<|im_start|>assistant\n<think></think>"
        );
    }
}
