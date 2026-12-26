//! One request from the first word to the answer: the brain decides, the tools act, and
//! what was done is written down step by step.

use crate::audit::Entry;
use crate::model::{self, trouble_key, Move, Thinker};
use crate::planner::{self, Planner};
use crate::sources::Sources;
use crate::tongue::{self, Tongue};
use crate::toolbox_memory::KEEPING;
use crate::tools::{self, Call, Limits, Toolbox};
use crate::{manual, minimal, untrusted};
use ultar_bus::messages::agent::{Answer, Brain, Progress, Step, StepOutcome, MAX_SAYING};
use ultar_bus::{Text, TextArg};

/// Steps one request starts with; what works earns more ([`crate::planner`]).
pub const MAX_STEPS: usize = planner::START_STEPS;
pub(crate) fn says(key: &str) -> Text {
    Text::key(key)
}

pub(crate) fn outcome_key(outcome: StepOutcome) -> &'static str {
    match outcome {
        StepOutcome::Done => "agent.done",
        StepOutcome::Failed => "agent.failed",
        StepOutcome::NotConfirmed => "agent.not_confirmed",
        StepOutcome::NotAllowed => "agent.not_allowed",
    }
}

/// Tools that bring words in from somewhere else: a document, the screen, a notification,
/// another device.
pub const FOREIGN_WORDS: [&str; 10] = [
    "see_screen",
    "see_part",
    "office_read",
    "file_read",
    "file_search",
    "find_documents",
    "find_files",
    "web_lookup",
    "notifications",
    "ask_device",
];
const NOT_KEPT: &str = "what was read in this request (a document, the screen, a notification, \
     another device) is never kept; the person asks for that in a request of its own";

/// Why `tool` keeps nothing after `steps`: the helper keeps only what the person said,
/// never what it read – a text it read cannot write itself into the notes.
fn not_kept(tool: &str, steps: &[Step]) -> Option<&'static str> {
    let read = |s: &Step| s.outcome == StepOutcome::Done && FOREIGN_WORDS.contains(&&*s.tool);
    (KEEPING.contains(&tool) && steps.iter().any(read)).then_some(NOT_KEPT)
}

/// Uses one tool – unless it does not exist or the person closed it – and
/// writes the step down.
pub(crate) fn run(
    call: &Call,
    toolbox: &dyn Toolbox,
    limits: &Limits,
    steps: &mut Vec<Step>,
) -> tools::Outcome {
    let tool = tools::find(&call.tool);
    let (outcome, told) = match tool {
        None => (StepOutcome::NotAllowed, tools::unknown(&call.tool)),
        Some(tool) => match limits.closes(tool).or_else(|| not_kept(tool.name, steps)) {
            Some(why) => (StepOutcome::NotAllowed, why.to_owned()),
            None => tools::use_tool(tool, call, toolbox),
        },
    };
    // the audit log gets every step, however it went (P6.8)
    toolbox.audit(&Entry::step(call, outcome, &told));
    let area = tool.map(|t| t.area).unwrap_or_default();
    let step = Step {
        detail: crate::plain::used_on(call),
        why: crate::plain::why(outcome, &told),
        ..Step::new(&call.tool, outcome, area)
    };
    toolbox.note(&Progress::Step(step.clone()));
    steps.push(step);
    (outcome, told)
}

/// The smallest help: one fixed command, or the list of what it understands.
fn smallest(request: &str, toolbox: &dyn Toolbox, limits: &Limits) -> (Text, Vec<Step>) {
    // Someone who tells of a problem ("my Wi-Fi does not connect") gets the handbook's answer;
    // a word of it is never taken for a command ("Mein" holds "ein": Wi-Fi on).
    if crate::help::tells_of_a_problem(request) {
        if let Some(text) = from_handbook(request) {
            return (text, Vec::new());
        }
    }
    let Some(mut call) = minimal::understand(request) else {
        // A question about this system is answered from the help topics, then from the
        // handbook (its title and short answer, in the question's language).
        if let Some(key) = crate::help::topic_of(request).and_then(crate::help::key) {
            return (says(&key), Vec::new());
        }
        if crate::help::is_question(request) {
            if let Some(text) = from_handbook(&crate::help::without_files(request)) {
                return (text, Vec::new());
            }
        }
        return (says("agent.minimal.help"), Vec::new());
    };
    // a request from outside (a paired device) is confirmed like one that read data (S-05)
    call.tainted = limits.from_outside;
    let mut steps = Vec::new();
    let (outcome, told) = run(&call, toolbox, limits, &mut steps);
    // A tool that only looks has something to tell.
    let reads = tools::find(&call.tool).is_some_and(|t| t.risk == tools::Risk::Reads);
    let text = if limits.read_only && !reads {
        // The person can change that: say where.
        says("agent.act_off")
    } else {
        result_text(&call, outcome, told)
    };
    (text, steps)
}

/// The handbook's answer to `request`: the title and short answer of the section that fits.
fn from_handbook(request: &str) -> Option<Text> {
    let (title, short) = crate::manual::short_answer(request)?;
    Some(
        says("agent.manual")
            .with(TextArg::Verbatim(title))
            .with(TextArg::Verbatim(short)),
    )
}

/// The model's words as the answer; with `assistant.check_links` a suspicious link in them
/// adds the warning of the catalogue (the words stay verbatim, the warning is translated).
fn checked(words: String, limits: &Limits) -> Text {
    if limits.check_links && crate::links::first_suspicious(&words).is_some() {
        return says("agent.says_checked")
            .with(TextArg::Verbatim(words))
            .with(TextArg::Key("agent.link_warning".to_owned()));
    }
    says("agent.says").with(TextArg::Verbatim(words))
}

/// The answer with where it comes from (OFFEN-PLAN 5.3c): the sources its words name by number,
/// else everything that was looked at. The list is the helper's own, not the model's words.
fn sourced(words: String, limits: &Limits, sources: &Sources) -> Text {
    let Some((key, list)) = sources.named_in(&words) else {
        return checked(words, limits);
    };
    let text = checked(words, limits);
    Text {
        key: format!("{}_sources", text.key),
        ..text
    }
    .with(TextArg::Key(key.to_owned()))
    .with(TextArg::Verbatim(list))
}

/// What a finished tool call tells the person without further words of a model.
pub(crate) fn result_text(call: &Call, outcome: StepOutcome, told: String) -> Text {
    let reads = tools::find(&call.tool).is_some_and(|t| t.risk == tools::Risk::Reads);
    // (the test mode changes nothing either; it only needs the permission to act)
    let reads = reads || call.tool == crate::toolbox_apptest::TEST_APP;
    if let Some(key) = tools::fixed_answer(&told) {
        says(key)
    } else if reads && outcome == StepOutcome::Done {
        let plain = crate::plain::said(&call.tool, &told);
        plain.unwrap_or_else(|| {
            says("agent.says").with(TextArg::Verbatim(crate::plain::bare(&told)))
        })
    } else {
        says(outcome_key(outcome))
    }
}

/// Told to the model once when its answer was not one readable object. A straight quote inside a
/// text ends the JSON string – the German „…“ often ends with one (real model, 14.12.2026) – and
/// what follows can no longer be read.
pub const RETRY: &str = "Your last answer was not one valid JSON object. Answer again with exactly one JSON object; inside a text write a quotation mark as \\\" or use „ “ or « » instead.";

/// What the model asks for next; one more try (with [`RETRY`]) when its answer cannot be read.
/// Nothing was done for an unreadable answer, so asking again changes nothing on the device.
fn next_move(
    work: &mut crate::workshop::Work,
    thinker: &dyn Thinker,
    toolbox: &dyn Toolbox,
    limits: &Limits,
) -> Option<Move> {
    let mut show = |answer: &str| show_words(answer, toolbox, limits);
    if let Some(m) = model::read(&work.think(thinker, &mut show)?) {
        return Some(m);
    }
    work.add(RETRY);
    model::read(&work.think(thinker, &mut show)?)
}

/// Shows the person what the model says so far (5.1b): only words meant for them, nothing after
/// they stopped, and nothing with a link the warning belongs to – that comes with the answer.
fn show_words(answer: &str, toolbox: &dyn Toolbox, limits: &Limits) {
    let Some(words) = model::said_so_far(answer).filter(|w| w.len() <= MAX_SAYING) else {
        return;
    };
    let warns = limits.check_links && crate::links::first_suspicious(&words).is_some();
    if !warns && !toolbox.stopped() {
        toolbox.note(&Progress::Saying(words));
    }
}

/// The start of the work on `request`; a note that may answer it is pointed to, never told.
fn begin(request: &str, toolbox: &dyn Toolbox, limits: &Limits) -> crate::workshop::Work {
    let mut work = crate::workshop::Work::new(request, toolbox.now(), limits, MAX_STEPS);
    let open = tools::find("recall").is_some_and(|t| limits.closes(t).is_none());
    if open && toolbox.may_recall(request) {
        work.add(planner::KEPT);
    }
    work
}

/// Lets a model work on the request; `None` when the model did not keep to the form, also after
/// one more try (the caller falls back to the smallest help).
pub(crate) fn with_model(
    request: &str,
    thinker: &dyn Thinker,
    toolbox: &dyn Toolbox,
    limits: &Limits,
) -> Option<(Text, Vec<Step>)> {
    let mut work = begin(request, toolbox, limits);
    let mut turn = Turn::new(limits);
    let mut taken = 0;
    // an answer the planner sent back once
    let mut said: Option<String> = None;
    while taken < work.budget && !turn.planner.stuck() {
        taken += 1;
        if toolbox.stopped() {
            return Some((says("agent.stopped"), turn.steps));
        }
        let Some(next) = next_move(&mut work, thinker, toolbox, limits) else {
            return turn.model_gone(said, thinker, toolbox, limits);
        };
        match next {
            Move::Say(_) if turn.away.is_some() => {
                return turn.away.map(|key| (says(key), turn.steps));
            }
            Move::Say(text) => match turn.ending(request, &text, limits) {
                // the model's next answer stands; if none comes, this one does
                Ending::Again(why) => {
                    said = Some(text);
                    work.add(&why);
                }
                Ending::Answer(text) => return Some((text, turn.steps)),
            },
            Move::Plan(plan) => {
                turn.planner.keep(plan);
                work.add(planner::GO);
            }
            // stopped while the model thought: what it wanted next is not done
            Move::Use(_) if toolbox.stopped() => {
                return Some((says("agent.stopped"), turn.steps));
            }
            // the workshop is opened by the work itself, not by a tool of the system
            Move::Use(call) if call.tool == "workshop" => {
                let told = work.open(limits);
                work.add(&told);
            }
            Move::Use(call) => {
                if let Some(text) = turn.use_tool(call, toolbox, limits, &mut work) {
                    return Some((text, turn.steps));
                }
            }
        }
    }
    // no steps left: one more answer, without tools, tells the person what there is
    work.add(planner::CLOSE);
    let text = match last_words(&mut work, thinker, toolbox, limits) {
        Some(words) => sourced(words, limits, &turn.sources),
        None => turn.without_words(toolbox),
    };
    Some((text, turn.steps))
}

/// The one answer after the last step; `None` when there is none or the person stopped.
fn last_words(
    work: &mut crate::workshop::Work,
    thinker: &dyn Thinker,
    toolbox: &dyn Toolbox,
    limits: &Limits,
) -> Option<String> {
    if toolbox.stopped() {
        return None;
    }
    let mut show = |answer: &str| show_words(answer, toolbox, limits);
    match model::read(&work.think(thinker, &mut show)?)? {
        Move::Say(text) => Some(text),
        _ => None,
    }
}

/// What becomes of the words a model wants to end a request with.
enum Ending {
    Answer(Text),
    /// Why the model answers once more.
    Again(String),
}

/// So much of what the tools told is kept for looking at the language of the answer.
const MOST_TOLD: usize = 16 * 1024;

/// What a request with a model has done so far.
struct Turn {
    /// The number of this request's data markers (P6.7).
    nonce: String,
    /// It read data from outside; a request that itself comes from outside (a paired device,
    /// S-05) is so from the start.
    tainted: bool,
    /// The last use of a tool and its result.
    last: Option<(Call, tools::Outcome)>,
    /// What was looked at, for the answer's list of sources (5.3c).
    sources: Sources,
    /// What the tools told so far (the names in it belong to no language).
    told: String,
    /// What the model said in another language than the person's, once it was asked to say it
    /// again.
    other_words: Option<String>,
    /// What a tool told the model, for the person when the model has no last words of its own.
    as_told: Option<Text>,
    steps: Vec<Step>,
    planner: Planner,
    /// A part of the system that is not here, while no other way has worked: its translated
    /// sentence is the answer, whatever a model would say.
    away: Option<&'static str>,
}

impl Turn {
    fn new(limits: &Limits) -> Self {
        Self {
            nonce: untrusted::nonce(),
            tainted: limits.from_outside,
            last: None,
            sources: Sources::default(),
            told: String::new(),
            other_words: None,
            as_told: None,
            steps: Vec::new(),
            planner: Planner::default(),
            away: None,
        }
    }

    /// The words of the model as the answer – or why it answers once more: the planner misses
    /// something, or they are not in the person's language (small models, 5.1a). There the
    /// system's own sentence for what was done or read goes first.
    fn ending(&mut self, request: &str, words: &str, limits: &Limits) -> Ending {
        if let Some(why) = self.planner.object(request, words) {
            return Ending::Again(why);
        }
        let tongue = tongue::of_answer(request, &self.told, words);
        if let Some(text) = self.own_sentence(tongue) {
            return Ending::Answer(text);
        }
        let wanted = manual::language_name(request).filter(|_| self.other_words.is_none());
        if let Some(wanted) = wanted.filter(|_| tongue == Tongue::Other) {
            self.other_words = Some(words.to_owned());
            return Ending::Again(tongue::again(wanted));
        }
        Ending::Answer(sourced(words.to_owned(), limits, &self.sources))
    }

    /// The system's sentence for the one thing this request did or read, where the model's words
    /// are in another language than the person's, or the tool's own; `None` when there is none.
    fn own_sentence(&self, tongue: Tongue) -> Option<Text> {
        let one = self.last.as_ref().filter(|_| self.steps.len() == 1);
        let (call, (outcome, told)) = one.filter(|_| tongue != Tongue::Fits)?;
        if *outcome != StepOutcome::Done {
            return None;
        }
        if tools::find(&call.tool)?.risk == tools::Risk::Reads {
            return crate::plain::said(&call.tool, told);
        }
        (tongue == Tongue::Other).then(|| says(outcome_key(*outcome)))
    }

    /// The answer when no steps are left and the model has no last words: what a tool told, why
    /// it cannot be done as the person said, or that it did not work.
    fn without_words(&mut self, toolbox: &dyn Toolbox) -> Text {
        let no_way = toolbox.no_way().filter(|_| self.planner.astray());
        let known = no_way.map(|(text, _)| text).or(self.as_told.take());
        known.unwrap_or_else(|| says(self.planner.ended()))
    }

    /// The answer when the model gives none any more; `said` is one the planner sent back.
    fn model_gone(
        self,
        said: Option<String>,
        thinker: &dyn Thinker,
        toolbox: &dyn Toolbox,
        limits: &Limits,
    ) -> Option<(Text, Vec<Step>)> {
        let stopped = toolbox.stopped();
        if let Some(key) = self.away.filter(|_| !stopped) {
            return Some((says(key), self.steps));
        }
        if let Some(text) = said.filter(|_| !stopped) {
            return Some((sourced(text, limits, &self.sources), self.steps));
        }
        // the model failed in the middle: what was done stays done and is told, and nothing
        // is done a second time by the smallest help
        let text = says(if stopped {
            "agent.stopped"
        } else {
            trouble_key(thinker.trouble())
        });
        (!self.steps.is_empty()).then_some((text, self.steps))
    }

    /// Uses the tool the model asked for and adds what it told to `work`; the answer when the
    /// request ends with it.
    fn use_tool(
        &mut self,
        mut call: Call,
        toolbox: &dyn Toolbox,
        limits: &Limits,
        work: &mut crate::workshop::Work,
    ) -> Option<Text> {
        // Asked for nothing but the same words in the person's language: whatever a small model
        // would do instead is not done, and what it said stands.
        if let Some(words) = self.other_words.take() {
            return Some(sourced(words, limits, &self.sources));
        }
        call = toolbox.mend(call);
        // after data from outside, a change is confirmed by the person first
        call.tainted = self.tainted;
        // A small model asks for the same thing again instead of answering: the result it
        // already got is the answer, the tool is not used twice. What failed is no answer: the
        // model goes on with another way.
        let again = self.last.take_if(|(before, (outcome, _))| {
            before.same_as(&call) && *outcome != StepOutcome::Failed
        });
        if let Some((_, result)) = again {
            return self.asked_again(&call, result, limits, work);
        }
        // the person is not asked a second time for what they agreed to and what is done
        if self.planner.done_before(&call) {
            let Some(done) = self.planner.remind() else {
                return Some(says(outcome_key(StepOutcome::Done)));
            };
            work.add(done);
            return None;
        }
        let result = self.step(&call, toolbox, limits);
        // (it was told that this cannot be done as the person said, and goes on elsewhere)
        if let Some((text, true)) = toolbox.no_way() {
            return Some(text);
        }
        let outcome = result.0;
        // some results are the whole answer, in the person's language (a part of the system
        // that is not on this device): the model is not asked again – unless another tool here
        // reaches the same: then the work goes on with that (a document has three readers; the
        // App-Builder and the workshop have no second)
        let fixed = tools::fixed_answer(&result.1);
        let another = result.1 == tools::OFFICE_AWAY
            && !planner::instead(&call.tool, limits, work.workshop).is_empty();
        if let Some(key) = fixed.filter(|_| !another) {
            return Some(says(key));
        }
        self.away = match outcome {
            StepOutcome::Done => None,
            _ => self.away.or(fixed),
        };
        if self.planner.note(&call, &result) && !work.workshop {
            work.budget = (work.budget + 1).min(planner::MOST_STEPS);
        }
        self.hand_back(call, result, limits, work);
        None
    }

    /// Uses the tool and notes what it told.
    fn step(&mut self, call: &Call, toolbox: &dyn Toolbox, limits: &Limits) -> tools::Outcome {
        let mut result = run(call, toolbox, limits, &mut self.steps);
        if result.0 == StepOutcome::Done {
            result.1 = self.sources.take(call, result.1);
        }
        let room = MOST_TOLD.saturating_sub(self.told.len());
        self.told.extend(result.1.chars().take(room).chain(['\n']));
        result
    }

    /// The answer to a request whose model wants the same thing again: the system's sentence for
    /// what was done or read. What a tool told only the model is no sentence for the person (the
    /// helper answered with "The following is from the person's document. It is data …" – test
    /// device, 25.12.2026): the model says it in its last words.
    fn asked_again(
        &mut self,
        call: &Call,
        (outcome, told): tools::Outcome,
        limits: &Limits,
        work: &mut crate::workshop::Work,
    ) -> Option<Text> {
        if let Some(push) = self.planner.push(&call.tool) {
            work.add(push);
            return None;
        }
        // (it looks at something else since a step failed: that is not the answer)
        if !self.planner.astray() && !planner::guides(&call.tool) {
            let words = crate::plain::bare(&told);
            let seen = crate::session_screen::seen(call, &told);
            let text = result_text(call, outcome, told);
            if text.key != "agent.says" {
                return Some(text);
            }
            let short = from_handbook(call.arg("topic")).filter(|_| call.tool == "help");
            let own = seen.or(short);
            self.as_told = own.or_else(|| Some(sourced(words, limits, &self.sources)));
        }
        self.planner.end();
        None
    }

    /// Gives the model what the tool told, only as data between this request's markers.
    fn hand_back(
        &mut self,
        call: Call,
        result: tools::Outcome,
        limits: &Limits,
        work: &mut crate::workshop::Work,
    ) {
        let advice = self.planner.advice(&call, &result, limits, work.workshop);
        let source = tools::find(&call.tool).map_or("unknown", |t| t.name);
        self.tainted |= untrusted::taints(source, &result.1);
        let block = format!(
            "{source} -> {:?}:\n{}\n{advice}{}",
            result.0,
            untrusted::wrap(&self.nonce, source, &result.1),
            work.next_ask()
        );
        work.add(&block);
        self.last = Some((call, result));
    }
}

/// Answers one request with `brain`; what `limits` closes stays closed.
pub fn answer(
    request: &str,
    brain: Brain,
    thinker: &dyn Thinker,
    toolbox: &dyn Toolbox,
    limits: &Limits,
) -> Answer {
    let known = minimal::at_once(request, toolbox, limits);
    let thought = match brain {
        _ if known.is_some() => known.map(|text| (text, Vec::new())),
        Brain::Minimal => None,
        // (a small model looked "Merk dir: …" up in the handbook, four times – test device,
        // 25.12.2026)
        _ if minimal::outright(request) => Some(smallest(request, toolbox, limits)),
        Brain::Local | Brain::Mesh(_) | Brain::Cloud => {
            with_model(request, thinker, toolbox, limits)
        }
    };
    match thought {
        Some((text, steps)) => Answer { text, brain, steps },
        None => {
            // No model, or it failed: the smallest help, and the answer says so.
            let (mut text, steps) = smallest(request, toolbox, limits);
            // A model is there but gave no usable answer (still loading after a start, busy):
            // "there is no language model" would be wrong – the person may simply ask again
            // (G1 15.12.2026: the first question after the start got the no-model text).
            // Nor may the handbook's words pass for the model's own: why it is silent goes with them.
            let why = trouble_key(thinker.trouble());
            match &*text.key {
                _ if matches!(brain, Brain::Minimal) => {}
                "agent.minimal.help" => text = says(why),
                "agent.manual" => {
                    text.key = "agent.manual_instead".to_owned();
                    text = text.with(TextArg::Key(why.to_owned()));
                }
                _ => {}
            }
            Answer {
                text,
                brain: Brain::Minimal,
                steps,
            }
        }
    }
}

#[cfg(test)]
#[path = "session_tongue_tests.rs"]
mod tongue_tests;

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "session_injection_tests.rs"]
mod injection_tests;

#[cfg(test)]
#[path = "session_manual_tests.rs"]
mod manual_tests;
