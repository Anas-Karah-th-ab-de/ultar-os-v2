//! The parts of [`super::AgentService`] for what the person told the helper to keep
//! (OFFEN-PLAN 5.3a): the person's own surface reads, changes and removes the notes and tasks
//! (`agent.memory`, `agent.memory_forget`, `agent.memory_edit`; the bus policy lets only
//! Settings ask), and a task whose time has come shows once as a reminder card.
//!
//! A reminder waits while incognito is on (nothing kept is read then) and while the session
//! is locked or the lock screen has not told yet (a card would show the task on the lock
//! screen).

use crate::audit;
use crate::memory::{Book, Edit, Which};
use crate::service::AgentService;
use ultar_bus::messages::agent::{
    Card, CardState, Memory, MemoryEdit, MemoryEdited, MemoryForget, MemoryForgotten, MemoryKind,
    MemoryList, MemoryNote, MemoryTask,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest, Text, TextArg};
use ultar_service::log::{Level, Record};
use ultar_svckit::Bus;

/// Every note and task of `book`, as the page shows them.
fn list(book: &Book) -> MemoryList {
    let notes = book.notes().into_iter().map(|(id, n)| MemoryNote {
        id,
        at: n.at,
        text: n.text,
        used: n.used,
    });
    let tasks = book.tasks().into_iter().map(|(id, t)| MemoryTask {
        id,
        at: t.at,
        text: t.text,
        done: t.done,
        due: t.due,
    });
    MemoryList {
        kept_nowhere: false,
        notes: notes.collect(),
        tasks: tasks.collect(),
    }
}

/// The answer to an edit (`None`: nothing is kept on this device).
fn edited(result: Option<Result<(), Edit>>) -> MemoryEdited {
    match result {
        None | Some(Err(Edit::Failed)) => MemoryEdited::Failed,
        Some(Ok(())) => MemoryEdited::Done,
        Some(Err(Edit::NoEntry)) => MemoryEdited::NoEntry,
        Some(Err(Edit::BadText)) => MemoryEdited::BadText,
    }
}

impl AgentService {
    /// Answers `agent.memory`, `agent.memory_forget` and `agent.memory_edit`; any other request
    /// comes back unanswered.
    pub(in crate::service) fn memory_request(
        &mut self,
        request: IncomingRequest,
    ) -> Option<IncomingRequest> {
        let book = self.kept.as_ref().map(|k| k.memory.clone());
        match request.method() {
            m if m == Memory::METHOD => {
                let _ = request.reply(&book.map_or_else(MemoryList::nowhere, |b| list(&b)));
            }
            m if m == MemoryForget::METHOD => match request.decode::<MemoryForget>() {
                Ok(asked) => {
                    let tasks = asked.kind == MemoryKind::Task;
                    let which = asked.id.map_or(Which::All, Which::One);
                    let removed = book.map_or(0, |book| book.remove(tasks, which));
                    self.audit_memory(tasks, false, removed > 0);
                    let _ = request.reply(&MemoryForgotten { removed });
                }
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            },
            m if m == MemoryEdit::METHOD => match request.decode::<MemoryEdit>() {
                Ok(asked) => {
                    let tasks = asked.kind == MemoryKind::Task;
                    let edited = edited(book.map(|b| b.edit(tasks, asked.id, &asked.text)));
                    self.audit_memory(tasks, true, edited == MemoryEdited::Done);
                    let _ = request.reply(&edited);
                }
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            },
            _ => return Some(request),
        }
        None
    }

    /// The person changed or removed by hand: the audit log keeps that it happened, not what.
    fn audit_memory(&self, tasks: bool, edit: bool, ok: bool) {
        let record = Record::new(Level::Notice, audit::KEY_MEMORY)
            .flag("tasks", tasks)
            .flag("edit", edit)
            .flag("ok", ok);
        self.guard.audit.write(record);
    }

    /// Shows each task whose time has come as a card, once – not while incognito, not while
    /// the session is locked or its state is unknown.
    pub(in crate::service) fn remind_due(&mut self, bus: &Bus<'_, Self>) {
        if !self.guard.session_open() {
            return;
        }
        let Some(book) = self.memory() else {
            return;
        };
        for (_, task) in book.take_due(crate::service::now()) {
            self.next += 1;
            bus.publish(&Card {
                id: self.next,
                state: CardState::Done,
                request: String::new(),
                text: Text::key("agent.reminder").with(TextArg::Verbatim(task.text)),
            });
        }
    }
}
