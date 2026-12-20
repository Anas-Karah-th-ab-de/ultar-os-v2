//! The parts of [`super::AgentService`] for what the person told the helper to keep
//! (OFFEN-PLAN 5.3a): the person's own surface reads, changes and removes the notes and tasks
//! (`agent.memory`, `agent.memory_forget`, `agent.memory_edit`; the bus policy lets only
//! Settings ask), and a task whose time has come shows once as a reminder card.
//!
//! A reminder waits while incognito is on (nothing kept is read then) and while the session
//! is locked or the lock screen has not told yet (a card would show the task on the lock
//! screen).

use super::AgentService;
use crate::audit;
use crate::memory::{Edit, Which};
use ultar_bus::messages::agent::{
    Card, CardState, Memory, MemoryEdit, MemoryEdited, MemoryForget, MemoryForgotten, MemoryKind,
    MemoryList, MemoryNote, MemoryTask,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest, Text, TextArg};
use ultar_service::log::{Level, Record};
use ultar_svckit::Bus;

impl AgentService {
    /// Whether `method` is one of the person's calls about the notes and tasks.
    pub(super) fn memory_request_of(&self, method: &str) -> bool {
        [Memory::METHOD, MemoryForget::METHOD, MemoryEdit::METHOD].contains(&method)
    }

    /// Answers `agent.memory`, `agent.memory_forget` and `agent.memory_edit`; `false`: the
    /// request is none of them.
    pub(super) fn memory_request(&mut self, request: IncomingRequest) -> bool {
        let book = self.kept.as_ref().map(|k| k.memory.clone());
        match request.method() {
            m if m == Memory::METHOD => {
                let list = book.map_or(
                    MemoryList {
                        kept_nowhere: true,
                        ..MemoryList::default()
                    },
                    |book| MemoryList {
                        kept_nowhere: false,
                        notes: book
                            .notes()
                            .into_iter()
                            .map(|(id, n)| MemoryNote {
                                id,
                                at: n.at,
                                text: n.text,
                            })
                            .collect(),
                        tasks: book
                            .tasks()
                            .into_iter()
                            .map(|(id, t)| MemoryTask {
                                id,
                                at: t.at,
                                text: t.text,
                                done: t.done,
                                due: t.due,
                            })
                            .collect(),
                    },
                );
                let _ = request.reply(&list);
            }
            m if m == MemoryForget::METHOD => {
                let Ok(asked) = request.decode::<MemoryForget>() else {
                    let _ = request.fail(ErrorCode::BadPayload);
                    return true;
                };
                let which = asked.id.map_or(Which::All, Which::One);
                let tasks = asked.kind == MemoryKind::Task;
                let removed = book.map_or(0, |book| book.remove(tasks, which));
                // the person removed it by hand: the audit log keeps that it happened, not what
                let record = Record::new(Level::Notice, audit::KEY_MEMORY)
                    .flag("tasks", tasks)
                    .flag("edit", false)
                    .flag("ok", removed > 0);
                self.guard.audit.write(record);
                let _ = request.reply(&MemoryForgotten { removed });
            }
            m if m == MemoryEdit::METHOD => {
                let Ok(asked) = request.decode::<MemoryEdit>() else {
                    let _ = request.fail(ErrorCode::BadPayload);
                    return true;
                };
                let tasks = asked.kind == MemoryKind::Task;
                let edited = match book.map(|b| b.edit(tasks, asked.id, &asked.text)) {
                    None => MemoryEdited::Failed,
                    Some(Ok(())) => MemoryEdited::Done,
                    Some(Err(Edit::NoEntry)) => MemoryEdited::NoEntry,
                    Some(Err(Edit::BadText)) => MemoryEdited::BadText,
                    Some(Err(Edit::Failed)) => MemoryEdited::Failed,
                };
                let record = Record::new(Level::Notice, audit::KEY_MEMORY)
                    .flag("tasks", tasks)
                    .flag("edit", true)
                    .flag("ok", edited == MemoryEdited::Done);
                self.guard.audit.write(record);
                let _ = request.reply(&edited);
            }
            _ => return false,
        }
        true
    }

    /// Shows each task whose time has come as a card, once – not while incognito, not while
    /// the session is locked or its state is unknown.
    pub(super) fn remind_due(&mut self, bus: &Bus<'_, Self>) {
        if !self.guard.session_open() {
            return;
        }
        let Some(book) = self.memory() else {
            return;
        };
        for (_, task) in book.take_due(super::now()) {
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
