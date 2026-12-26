//! The work of one request with a model: the rules it gets, the prompt that grows with every
//! result, and the workshop (WERKSTATT-PLAN W3/W5).
//!
//! A request starts with the short list of tools and [`MAX_STEPS`](crate::session::MAX_STEPS)
//! steps. When the model opens the workshop (`workshop`), the rules become the workshop's (its
//! tools, how it works there), the request gets [`WORKSHOP_STEPS`] steps and the model room for
//! a whole source file per answer. The prompt then keeps the request and as many of the latest
//! results as fit [`WORKSHOP_PROMPT`]: older results are left out whole, never cut in the middle,
//! so a result's data markers always stay a pair.

use crate::clock::Now;
use crate::model::{self, Thinker};
use crate::tools::{self, Limits};

/// Steps of a request in the workshop: write, test, fix, build, many times over.
pub const WORKSHOP_STEPS: usize = 60;
/// Longest prompt in the workshop, in bytes: with the workshop's rules and a long answer it
/// stays inside the 16 384 tokens the device's model has (`ultar-llm` `auto_ctx`).
pub const WORKSHOP_PROMPT: usize = 28_000;
/// What the prompt says when older results were left out.
const LEFT_OUT: &str = "\n(earlier results of this request are left out)";

/// The language to answer in as every ask names it, with the way the system speaks to a person
/// in it. In the rules alone it was lost: Qwen3 1.7B kept to "Sie" (25.12.2026).
fn spoken(tongue: &'static str) -> &'static str {
    match tongue {
        "German" => "German (du, never Sie)",
        other => other,
    }
}

/// The model's side of one request.
pub struct Work {
    /// The rules.
    pub system: String,
    /// The workshop is open.
    pub workshop: bool,
    /// How many steps the request may take.
    pub budget: usize,
    prompt: String,
    /// Where each result starts in `prompt` (the request before the first).
    blocks: Vec<usize>,
    /// The language to answer in. The rules say it too, but small models forget the first of a long
    /// text: Ministral 3 3B told every Arabic and German request its result in English (5.1a).
    tongue: Option<&'static str>,
}

impl Work {
    /// The start of a request that came at `now` (`None`: the day and the time are not known).
    pub fn new(request: &str, now: Option<Now>, limits: &Limits, steps: usize) -> Self {
        let tongue = crate::manual::language_name(request).map(spoken);
        let mut prompt = format!("The person asks: {request}");
        // (behind the request: what a model keeps of the last one, the rules, stays as it was)
        if let Some(now) = now {
            prompt.push_str(&format!("\n(It is now {}.)", now.told()));
        }
        if let Some(tongue) = tongue {
            prompt.push_str(&format!("\n(What you say to them is in {tongue}.)"));
        }
        Self {
            system: model::system_prompt(limits),
            workshop: false,
            budget: steps,
            prompt,
            blocks: Vec::new(),
            tongue,
        }
    }

    /// The prompt as the model gets it now.
    pub fn prompt(&self) -> &str {
        &self.prompt
    }

    /// The model's next answer (long in the workshop); `show`: [`Thinker::think_shown`].
    pub fn think(&self, thinker: &dyn Thinker, show: &mut dyn FnMut(&str)) -> Option<String> {
        thinker.think_shown(&self.system, &self.prompt, self.workshop, show)
    }

    /// Opens the workshop; what to tell the model (the person may have switched it off).
    pub fn open(&mut self, limits: &Limits) -> String {
        let closed = tools::find("workshop").and_then(|t| limits.closes(t));
        if let Some(why) = closed {
            return format!("workshop -> NotAllowed: {why}");
        }
        self.workshop = true;
        self.system = model::workshop_prompt(limits);
        self.budget = self.budget.max(WORKSHOP_STEPS);
        "workshop -> Done: the workshop is open, its tools are listed in your rules. Continue with the request.".to_owned()
    }

    /// What to ask after a result.
    pub fn next_ask(&self) -> String {
        let tongue = self.tongue.map_or(String::new(), |t| format!("in {t} "));
        if self.workshop {
            format!("Continue with the next step of the work; when it is done or cannot be done, tell the person {tongue}with {{\"say\":\"text\"}}.")
        } else {
            format!("Now tell the person the result {tongue}with {{\"say\":\"text\"}}; use another tool only if the request needs more.")
        }
    }

    /// Adds a result (and what to ask next); in the workshop older results go when it grows.
    pub fn add(&mut self, block: &str) {
        self.blocks.push(self.prompt.len());
        self.prompt.push('\n');
        self.prompt.push_str(block);
        if self.workshop {
            self.trim();
        }
    }

    fn trim(&mut self) {
        if self.prompt.len() <= WORKSHOP_PROMPT {
            return;
        }
        let Some(&first) = self.blocks.first() else {
            return;
        };
        let head = self.prompt[..first].to_owned();
        let room = WORKSHOP_PROMPT.saturating_sub(head.len() + LEFT_OUT.len());
        let end = self.prompt.len();
        // the earliest result from which the rest fits; the latest always stays
        let keep = self
            .blocks
            .iter()
            .copied()
            .find(|&b| end - b <= room)
            .or_else(|| self.blocks.last().copied())
            .unwrap_or(first);
        if keep == first {
            return;
        }
        let tail = self.prompt[keep..].to_owned();
        self.prompt = format!("{head}{LEFT_OUT}{tail}");
        let shift = keep - (head.len() + LEFT_OUT.len());
        self.blocks = self
            .blocks
            .iter()
            .filter(|&&b| b >= keep)
            .map(|&b| b - shift)
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workshop_has_its_own_tools_and_more_steps() {
        let limits = Limits::default();
        let mut w = Work::new("make me an app", None, &limits, 6);
        assert!(w.system.contains("- workshop(") && !w.system.contains("- code_write("));
        let told = w.open(&limits);
        assert!(told.contains("Done") && w.workshop && w.budget == WORKSHOP_STEPS);
        assert!(w.system.contains("- code_write(") && w.system.contains("- app_change("));
        assert!(!w.system.contains("- set_volume(") && !w.system.contains("- workshop("));
    }

    /// Every ask names the language of the request, the last one too: small models go by what stands
    /// last. A request whose words belong to both languages leaves it to the model.
    #[test]
    fn every_ask_says_in_which_language_to_answer() {
        let limits = Limits::default();
        for (request, tongue) in [
            ("كم نسبة البطارية؟", "Arabic"),
            ("Wie laut ist es gerade?", "German (du, never Sie)"),
            ("how full is my disk?", "English"),
        ] {
            let mut w = Work::new(request, None, &limits, 6);
            assert!(w
                .prompt()
                .starts_with(&format!("The person asks: {request}\n")));
            assert!(
                w.prompt().ends_with(&format!(" is in {tongue}.)")),
                "{request}"
            );
            let told = format!("in {tongue} with {{\"say\"");
            assert!(w.next_ask().contains(&told), "{request}");
            w.open(&limits);
            assert!(w.next_ask().contains(&told), "{request}");
        }
        let w = Work::new("Bluetooth", None, &limits, 6);
        assert_eq!(w.prompt(), "The person asks: Bluetooth");
        assert!(w.next_ask().contains("the result with {"));
    }

    /// The day and the time stand behind the request and before the language, and what a model has
    /// read of the rules stays its beginning.
    #[test]
    fn every_ask_says_what_day_and_time_it_is() {
        let limits = Limits::default();
        let at = |unix| crate::clock::at(unix, "Europe/Berlin");
        let ask = |unix| Work::new("Wann ist Neujahr?", at(unix), &limits, 6);
        let w = ask(1_798_252_019);
        assert_eq!(
            w.prompt(),
            "The person asks: Wann ist Neujahr?\n(It is now Saturday, 26 December 2026, 03:26, \
             time zone Europe/Berlin (UTC+01:00).)\n(What you say to them is in German (du, never \
             Sie).)"
        );
        let later = ask(1_798_252_019 + 60);
        assert!(w.system == later.system && w.prompt() != later.prompt());
    }

    #[test]
    fn a_closed_area_keeps_the_workshop_shut() {
        let limits = Limits {
            off: vec![ultar_bus::messages::agent::Area::Apps],
            ..Limits::default()
        };
        let mut w = Work::new("x", None, &limits, 6);
        assert!(w.open(&limits).contains("NotAllowed") && !w.workshop);
    }

    /// A model that answers from a script and notes whether it was asked for a long answer.
    struct Script(std::cell::RefCell<(Vec<String>, Vec<bool>)>);
    impl Thinker for Script {
        fn think(&self, _: &str, _: &str) -> Option<String> {
            let mut s = self.0.borrow_mut();
            s.1.push(false);
            (!s.0.is_empty()).then(|| s.0.remove(0))
        }
        fn think_long(&self, _: &str, _: &str) -> Option<String> {
            let mut s = self.0.borrow_mut();
            s.1.push(true);
            (!s.0.is_empty()).then(|| s.0.remove(0))
        }
    }
    struct Notes(std::cell::RefCell<Vec<tools::Call>>);
    impl tools::Toolbox for Notes {
        fn run(&self, call: &tools::Call) -> tools::Outcome {
            self.0.borrow_mut().push(call.clone());
            (
                ultar_bus::messages::agent::StepOutcome::Done,
                "ok".to_owned(),
            )
        }
        fn audit(&self, _: &crate::audit::Entry) -> bool {
            true
        }
    }

    #[test]
    fn a_request_in_the_workshop_works_past_six_steps_with_long_answers() {
        let limits = Limits {
            see_screen: true,
            ..Limits::default()
        };
        let mut script = vec![r#"{"tool":"workshop","args":{}}"#.to_owned()];
        script.push(r#"{"tool":"code_start","args":{"name":"Kasse"}}"#.to_owned());
        for n in 0..10 {
            script.push(format!(r#"{{"tool":"code_write","args":{{"project":"files://documents/Apps/kasse","file":"src/m{n}.rs","text":"pub fn f() {{}}"}}}}"#));
        }
        script.push(
            r#"{"tool":"code_build","args":{"project":"files://documents/Apps/kasse"}}"#.to_owned(),
        );
        script.push(r#"{"say":"fertig"}"#.to_owned());
        let model = Script(std::cell::RefCell::new((script, Vec::new())));
        let tools = Notes(std::cell::RefCell::new(Vec::new()));
        let a = crate::session::answer(
            "programmiere eine Kasse",
            ultar_bus::messages::agent::Brain::Local,
            &model,
            &tools,
            &limits,
        );
        let used: Vec<String> = tools.0.borrow().iter().map(|c| c.tool.clone()).collect();
        assert_eq!(used.len(), 12, "{used:?}");
        assert!(used.iter().all(|t| t != "workshop"));
        assert_eq!(a.steps.len(), 12);
        let long = &model.0.borrow().1;
        assert_eq!((long[0], long[1..].iter().all(|l| *l)), (false, true));
    }

    #[test]
    fn old_results_go_whole_and_the_request_stays() {
        let limits = Limits::default();
        let mut w = Work::new("build it", None, &limits, 6);
        w.open(&limits);
        for n in 0..40 {
            w.add(&format!(
                "code_read -> Done:\n<<<DATA x\n{}\n<<<END DATA x",
                format!("{n} ").repeat(400)
            ));
        }
        let p = w.prompt();
        assert!(p.len() <= WORKSHOP_PROMPT && p.starts_with("The person asks: build it"));
        assert!(p.contains(LEFT_OUT) && p.contains("39 39"));
        assert_eq!(
            p.matches("<<<DATA").count(),
            p.matches("<<<END DATA").count()
        );
    }
}
