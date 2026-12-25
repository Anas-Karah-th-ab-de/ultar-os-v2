//! One call of the helper as one run of the office program: started with a list of
//! arguments (no shell), talked to line by line, ended when the time is over. Nothing of the
//! program stays behind a call.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde_json::Value;
use ultar_bus::messages::office::{self, Described};

use crate::agent::{
    answer, arguments, dirs, document_id, open_args, request, result_text, save_args, Failure, Job,
    OPEN, SAVE,
};
use crate::describe;

/// How long the program may take to end by itself after its last answer.
const END_GRACE: Duration = Duration::from_secs(2);
/// How often the end of the program is looked for.
const END_POLL: Duration = Duration::from_millis(5);

/// Where and how the program runs.
#[derive(Debug, Clone)]
pub struct Office {
    /// The program (in the cell: the package's loader).
    pub program: PathBuf,
    /// Arguments before the server's own (in the cell: the loader's and the office program).
    pub lead: Vec<OsString>,
    /// The person's areas in the cell; each sub-folder is allowed to the program.
    pub areas: PathBuf,
    /// Variables the program gets on top of the cell's.
    pub env: Vec<(&'static str, OsString)>,
    /// Where a copy of the document is kept before a change is saved over it (the app's own data); `None`: no copy.
    pub backups: Option<PathBuf>,
    /// Longest time of one call, from the start of the program to its end.
    pub time: Duration,
    /// Longest line the program may answer with (one answer carries its result twice).
    pub line: usize,
}

impl Office {
    /// The limits of the contract.
    pub fn new(program: PathBuf, areas: PathBuf, env: Vec<(&'static str, OsString)>) -> Self {
        Self {
            program,
            lead: Vec::new(),
            backups: None,
            areas,
            env,
            time: Duration::from_millis(office::TIME_LIMIT_MS),
            line: 4 * office::MAX_RESULT,
        }
    }
}

enum Line {
    Text(Vec<u8>),
    TooLong,
    End,
}

/// Reads the program's lines, never more than `limit` bytes of one.
fn read_lines(output: impl Read, limit: usize, lines: &Sender<Line>) {
    let mut reader = BufReader::new(output);
    loop {
        let mut line = Vec::new();
        let read = (&mut reader)
            .take(limit as u64 + 1)
            .read_until(b'\n', &mut line);
        let next = match read {
            Ok(0) | Err(_) => Line::End,
            Ok(_) if line.len() > limit && line.last() != Some(&b'\n') => Line::TooLong,
            Ok(_) => Line::Text(line),
        };
        let last = !matches!(next, Line::Text(_));
        if lines.send(next).is_err() || last {
            return;
        }
    }
}

/// The running program and the two threads that carry its input and output, so that
/// neither a program that does not read nor one that does not write holds the call up.
struct Session {
    child: Child,
    input: Option<Sender<String>>,
    lines: Receiver<Line>,
    deadline: Instant,
    next_id: u64,
}

impl Session {
    fn start(office: &Office, args: Vec<OsString>) -> Result<Self, Failure> {
        let mut command = Command::new(&office.program);
        command.args(&office.lead);
        command.args(args);
        command.envs(office.env.iter().map(|(name, value)| (*name, value)));
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let deadline = Instant::now() + office.time;
        let mut child = command.spawn().map_err(|_| Failure::Program)?;
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Failure::Program);
        };
        let (input, requests) = channel::<String>();
        let (answers, lines) = channel();
        let limit = office.line;
        let writer = std::thread::Builder::new().spawn(move || {
            for line in requests {
                if stdin
                    .write_all(line.as_bytes())
                    .and_then(|()| stdin.write_all(b"\n"))
                    .and_then(|()| stdin.flush())
                    .is_err()
                {
                    return;
                }
            }
            // the last request is written: the input closes and the program ends
        });
        let reader = std::thread::Builder::new().spawn(move || read_lines(stdout, limit, &answers));
        let mut session = Self {
            child,
            input: Some(input),
            lines,
            deadline,
            next_id: 1,
        };
        if writer.is_err() || reader.is_err() {
            session.kill();
            return Err(Failure::Program);
        }
        Ok(session)
    }

    fn kill(&mut self) {
        self.input = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// The number of the next request.
    fn number(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Sends one request and waits for the program's line, at most until the deadline.
    fn exchange(&mut self, request: String) -> Result<String, Failure> {
        let sent = self
            .input
            .as_ref()
            .is_some_and(|input| input.send(request).is_ok());
        if !sent {
            return Err(Failure::Program);
        }
        let wait = self.deadline.saturating_duration_since(Instant::now());
        match self.lines.recv_timeout(wait) {
            Ok(Line::Text(line)) => String::from_utf8(line).map_err(|_| Failure::Program),
            Ok(Line::TooLong) => Err(Failure::Size),
            Ok(Line::End) | Err(RecvTimeoutError::Disconnected) => Err(Failure::Program),
            Err(RecvTimeoutError::Timeout) => Err(Failure::Time),
        }
    }

    /// Runs one tool and waits for its answer.
    fn call(
        &mut self,
        tool: &str,
        args: &serde_json::Map<String, Value>,
    ) -> Result<Value, Failure> {
        let id = self.number();
        answer(self.exchange(request(id, tool, args))?.trim_end(), id)
    }

    /// Closes the input and lets the program end; a program that stays is ended.
    fn end(&mut self) {
        self.input = None;
        let until = self.deadline.min(Instant::now() + END_GRACE);
        while Instant::now() < until {
            if matches!(self.child.try_wait(), Ok(Some(_)) | Err(_)) {
                return;
            }
            std::thread::sleep(END_POLL);
        }
        self.kill();
    }
}

/// Every tool as the program describes it, page by page.
fn told(session: &mut Session) -> Result<Vec<Described>, Failure> {
    let (mut tools, mut cursor) = (Vec::new(), None::<String>);
    for _ in 0..describe::MAX_PAGES {
        let id = session.number();
        let line = session.exchange(describe::request(id, cursor.as_deref()))?;
        let (more, next) = describe::page(line.trim_end(), id)?;
        tools.extend(more);
        cursor = next;
        if cursor.is_none() {
            break;
        }
    }
    Ok(tools)
}

fn talk(session: &mut Session, job: &Job, backups: Option<&Path>) -> Result<String, Failure> {
    let mut args = job.args.clone();
    let mut opened = None;
    if let Some(path) = &job.document {
        let id = document_id(&session.call(OPEN, &open_args(path))?)?;
        args.insert("document_id".to_owned(), Value::String(id.clone()));
        opened = Some((id, path));
    }
    if let (Some(dir), Some(file)) = (backups, job.writes_over()) {
        keep_copy(dir, &file).map_err(|_| Failure::Program)?;
    }
    let result = result_text(&session.call(&job.tool, &args)?)?;
    if let Some((id, path)) = opened.filter(|_| job.saves()) {
        // No change is saved over a document of which no copy could be kept; a tool that said
        // no comes not this far, so a call in vain leaves no copy behind.
        if let Some(dir) = backups {
            keep_copy(dir, path).map_err(|_| Failure::Program)?;
        }
        // not saved: the file is as it was, and the caller is told why
        session.call(SAVE, &save_args(&id, path))?;
    }
    Ok(result)
}

/// How many copies are kept; the oldest go first.
pub const BACKUPS: usize = 20;

/// Copies `document` into `dir` as `<nanoseconds since 1970>-<name>` and removes the oldest copies beyond
/// [`BACKUPS`]. A document that does not exist yet needs no copy.
pub fn keep_copy(dir: &Path, document: &Path) -> std::io::Result<()> {
    if !document.is_file() {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let name = document
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document");
    // the time down to the nanosecond: the names sort by age, and a name that was freed is not taken again
    let target = loop {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let target = dir.join(format!("{now:021}-{name}"));
        if !target.exists() {
            break target;
        }
    };
    std::fs::copy(document, target)?;
    let mut copies: Vec<PathBuf> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    copies.sort();
    let extra = copies.len().saturating_sub(BACKUPS);
    for old in copies.into_iter().take(extra) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// Ends the run after `outcome`: a program that kept to its form ends by itself, one that was too
/// slow, answered too much or broke its form is ended at once.
fn ended<T>(mut session: Session, outcome: Result<T, Failure>) -> Result<T, Failure> {
    match outcome {
        Ok(_) | Err(Failure::Tool(_)) => session.end(),
        Err(_) => session.kill(),
    }
    outcome
}

/// Runs `job` in the office program and returns the tool's result as JSON text.
pub fn run(office: &Office, job: &Job) -> Result<String, Failure> {
    let args = arguments(job.change, &dirs(&office.areas));
    let mut session = Session::start(office, args)?;
    let outcome = talk(&mut session, job, office.backups.as_deref());
    ended(session, outcome)
}

/// Every tool of the office program as it describes itself. The program names its changing tools
/// only when it may change something, so it is not started read-only – but without any folder:
/// it reaches no document.
pub fn list(office: &Office) -> Result<Vec<Described>, Failure> {
    let mut session = Session::start(office, arguments(true, &[]))?;
    let outcome = told(&mut session);
    ended(session, outcome)
}
