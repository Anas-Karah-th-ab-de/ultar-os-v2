//! Prüfungen zu [`super`]: je Familie die leere Denkphase und eine Ausgabe in der Form, wie sie die
//! Parser des mitgelieferten llama.cpp lesen (`common/parsers/*.cpp`). Aufgezeichnet von einem
//! laufenden Modell ist davon nichts; dafür fehlt hier eines, das kein Qwen ist und laut denkt.

use super::*;

const EMPTY: &str = "<think>\n\n</think>\n\n";
const ASK: &str = "<|im_start|>user\nhi<|im_end|>\n<|im_start|>assistant\n";

fn off(prompt: &str, template: &str, arch: &str) -> String {
    without_thinking(prompt.to_owned(), template, arch)
}

/// Was von `said` als Antwort ankommt: am Stück und Zeichen für Zeichen dasselbe.
fn answer(template: &str, prompt: &str, said: &str) -> String {
    let read = |pieces: &[&str]| {
        let mut thoughts = Thoughts::of(template, "", prompt).unwrap();
        let mut text = String::new();
        for piece in pieces {
            thoughts.push(piece, &mut text);
        }
        thoughts.finish(&mut text);
        text
    };
    let whole = read(&[said]);
    let each: Vec<&str> = said.split_inclusive(|_: char| true).collect();
    assert_eq!(read(&each), whole, "Zeichen für Zeichen: {said}");
    whole
}

/// Je Familie die leere Denkphase, wo sie hingehört – und nirgends sonst.
#[test]
fn a_model_answers_at_once_in_the_way_of_its_own_template() {
    // Qwen3 (mit Vorlage, und ohne eine nach der Bauart) und andere mit ChatML-Vorlage
    let quiet = format!("{ASK}{EMPTY}");
    for (template, arch) in [
        ("{{'<think>'}}", "qwen35moe"),
        ("", "qwen3"),
        ("… <think> …", "smollm3"),
        ("'<think>\\n\\n</think>\\n\\n'", "qwen3"),
    ] {
        assert_eq!(off(ASK, template, arch), quiet, "{arch}");
    }
    // die Vorlage schreibt die leere Denkphase ohne Leerzeilen (GLM), oder mit einer (Hunyuan)
    let glm = "[gMASK]<sop><|user|>\nhi<|assistant|>";
    let own = "'<think>\\n' + said + '</think>\\n' … {{ '\\n<think></think>' }}";
    assert_eq!(off(glm, own, "glm4moe"), format!("{glm}<think></think>"));
    let own = "{{- '<think>\\n\\n</think>\\n' }}";
    let hunyuan = "hi<｜hy_Assistant｜>";
    let quiet = format!("{hunyuan}<think>\n\n</think>\n");
    assert_eq!(off(hunyuan, own, "hunyuan-dense"), quiet);
    // jede andere Rollenmarke, mit der eine Vorlage die Antwort beginnt
    for prompt in [
        "<｜User｜>hi<｜Assistant｜>",
        glm,
        "<|user|>\nhi<|assistant|>\n",
        "[|user|]hi\n[|assistant|]",
        "<|im_start|>user<|im_sep|>hi<|im_end|><|im_start|>assistant<|im_sep|>",
        "<|im_user|>user<|im_middle|>hi<|im_end|><|im_assistant|>assistant<|im_middle|>",
    ] {
        assert_eq!(off(prompt, "<think>", ""), format!("{prompt}{EMPTY}"));
    }
}

/// Ebenso bei Familien mit eigenen Marken für das Denken.
#[test]
fn a_model_with_marks_of_its_own_answers_at_once_too() {
    for (prompt, template, empty) in [
        ("<s>[INST]hi[/INST]", "[THINK]", "[THINK][/THINK]"),
        (
            "<|start|>user<|message|>hi<|end|><|start|>assistant",
            "<|channel|>analysis",
            "<|channel|>final<|message|>",
        ),
        (
            "<|turn>user\nhi<turn|>\n<|turn>model\n",
            "'<|channel>thought\\n'",
            "<|channel>thought\n<channel|>",
        ),
        (
            "<|START_OF_TURN_TOKEN|><|CHATBOT_TOKEN|>",
            "<|START_THINKING|>",
            "<|START_THINKING|><|END_THINKING|>",
        ),
        (
            "<|begin|>user<|content|>hi<|end|><|begin|>assistant",
            "<|begin|>assistant<|think|><|end|>",
            "<|think|><|end|><|begin|>assistant<|content|>",
        ),
        (
            "<seed:bos>user\nhi<seed:eos><seed:bos>assistant\n",
            "<seed:think>",
            "<seed:think></seed:think>",
        ),
    ] {
        let quiet = format!("{prompt}{empty}");
        assert_eq!(off(prompt, template, ""), quiet);
        // schon geschlossen bleibt (bei Harmony und Solar steht dann der Antwortkanal offen)
        assert_eq!(off(&quiet, template, ""), quiet);
    }
}

#[test]
fn an_open_phase_is_closed_and_every_other_prompt_stays() {
    // die Vorlage öffnet die Denkphase schon (QwQ, neuere R1, Magistral)
    let open = format!("{ASK}<think>\n");
    assert_eq!(off(&open, "<think>", "qwen2"), format!("{ASK}{EMPTY}"));
    let open = "<s>[INST]hi[/INST][THINK]";
    assert_eq!(off(open, "[THINK]", ""), format!("{open}[/THINK]"));
    // schon geschlossen
    let shut = format!("{ASK}{EMPTY}");
    assert_eq!(off(&shut, "<think>", "smollm3"), shut);
    // ohne Denkphase, oder nicht am Anfang der Antwort (Granite denkt nur, wenn man es darum bittet)
    let granite = "<|start_of_role|>assistant<|end_of_role|>";
    for (prompt, template, arch) in [
        (ASK, "{{ messages }}", "qwen2"),
        (ASK, "", "llama"),
        ("<s>[INST]hi[/INST]", "[INST]", "llama"),
        ("<start_of_turn>model\n", "<start_of_turn>", "gemma3"),
        (granite, "between <think></think> and", "granite"),
    ] {
        assert_eq!(off(prompt, template, arch), prompt, "{arch}");
    }
}

/// Eine laute Denkphase kommt nie als Antwort an, in keiner Familie.
#[test]
fn what_a_model_thinks_aloud_is_no_answer() {
    let hunyuan = "'<think>' '<answer>' '</answer>'";
    let cohere = "<|START_THINKING|>";
    let solar = "<|begin|>assistant<|think|><|end|>";
    for (template, said) in [
        ("<think>", "<think>\nTwo, plus two?\n</think>\n\nFour."),
        ("<think>", "\n<think></think>Four."),
        ("[THINK]", "[THINK]Two, plus two?[/THINK]Four."),
        ("<|channel>", "<|channel>thought\nTwo?<channel|>Four."),
        (
            "<|channel|>",
            "<|channel|>analysis<|message|>Two?<|end|><|start|>assistant<|channel|>commentary\
             <|message|>I add.<|end|><|start|>assistant<|channel|>final<|message|>Four.",
        ),
        (
            "<|channel|>",
            "<|channel|>final <|constrain|>json<|message|>Four.<|end|>",
        ),
        (
            cohere,
            "<|START_THINKING|>Two?<|END_THINKING|><|START_RESPONSE|>Four.<|END_RESPONSE|>",
        ),
        (
            cohere,
            "<|START_THINKING|>Two?<|END_THINKING|><|START_TEXT|>Four.<|END_TEXT|>",
        ),
        (
            solar,
            "<|think|>Two?<|end|><|begin|>assistant<|content|>Four.<|end|>",
        ),
        ("<seed:think>", "<seed:think>Two?</seed:think>Four."),
        ("<mm:think>", "<mm:think>Two?</mm:think>Four."),
        (hunyuan, "<think>\nTwo?\n</think>\n<answer>\nFour.</answer>"),
    ] {
        assert_eq!(answer(template, ASK, said), "Four.", "{said}");
    }
    // die Vorlage hat die Denkphase geöffnet, das Modell schließt sie nur noch
    let open = format!("{ASK}<think>\n");
    assert_eq!(answer("<think>", &open, "Two?\n</think>\n\nFour."), "Four.");
    // beim Denken ging der Platz aus: Es gibt keine Antwort, auch keine halbe
    assert_eq!(answer("<think>", ASK, "<think>Two, plus </thi"), "");
    assert_eq!(answer("<think>", &open, "Two, plus"), "");
}

/// Die Denkphase war leer vorgegeben, und das Modell denkt trotzdem laut (Ministral 3 mit der Anweisung,
/// laut zu denken; am Rechner gesehen 25.12.2026): Die Marke fehlt in der Antwort, und `late` sagt, wo
/// sie wirklich beginnt.
#[test]
fn thoughts_after_an_empty_phase_are_known_at_their_mark() {
    let quiet = "[INST]hi[/INST][THINK][/THINK]";
    let read = |template: &str, prompt: &str, said: &str| {
        let mut thoughts = Thoughts::of(template, "", prompt).unwrap();
        let mut text = String::new();
        for piece in said.split_inclusive(|_: char| true) {
            thoughts.push(piece, &mut text);
        }
        thoughts.finish(&mut text);
        let late = thoughts.late();
        (text, late)
    };
    let (text, late) = read("[THINK]", quiet, "Two plus two.[/THINK]Four.");
    assert_eq!((&text[..late], &text[late..]), ("Two plus two.", "Four."));
    // ohne die Marke ist alles Antwort, auch wenn sie nur anfängt
    for said in ["Four.", "Four [/THIN", "[THINK]x[/THINK]Four."] {
        assert_eq!(read("[THINK]", quiet, said).1, 0, "{said}");
    }
    // war sie nicht vorgegeben, steht dort Text; `</think>` kann immer gemeint sein
    let said = "The mark [/THINK] closes it.";
    let open = "[INST]hi[/INST]";
    assert_eq!(read("[THINK]", open, said), (said.to_owned(), 0));
    let said = "It is </think>.";
    let empty = format!("{ASK}{EMPTY}");
    assert_eq!(read("<think>", &empty, said), (said.to_owned(), 0));
}

#[test]
fn an_answer_stays_whole() {
    for said in [
        "Four.",
        // jemand fragt nach den Marken selbst
        "Models write <think> before and </think> after.",
        "Use <answer> tags.",
        "a < b, a <t",
        "<th",
        "مرحبا، كيف حالك؟ <",
        "{\"say\":\"[THINK] is a mark\"}",
    ] {
        assert_eq!(answer("<think>", ASK, said), said);
    }
    // nach der Denkphase ebenso
    let said = "<think>x</think>\nThe tag <think> opens it.";
    assert_eq!(answer("<think>", ASK, said), "The tag <think> opens it.");
}

/// Rechenkerne lassen Steuerzeichen weg; nur die Marken der Familie kommen durch.
#[test]
fn only_the_control_tokens_of_the_family_are_marks() {
    let harmony = Thoughts::of("<|channel|>", "", ASK).unwrap();
    for token in ["<|channel|>", "<|message|>", "<|start|>", "<|end|>"] {
        assert!(harmony.names(token), "{token}");
    }
    for token in ["", "<|call|>", "<|im_end|>", "</s>"] {
        assert!(!harmony.names(token), "{token}");
    }
    let mistral = Thoughts::of("[INST] [THINK]", "", ASK).unwrap();
    assert!(mistral.names("[THINK]") && mistral.names("[/THINK]") && !mistral.names("[INST]"));
    assert!(Thoughts::of("{{ messages }}", "qwen3", ASK).is_none());
    assert!(Thoughts::of("", "gemma3", ASK).is_none());
    assert!(Thoughts::of("", "qwen3moe", ASK).is_some());
}
