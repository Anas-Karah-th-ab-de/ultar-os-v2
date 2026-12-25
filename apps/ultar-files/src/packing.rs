//! "Pack…" (OFFEN-PLAN 9.8b, board FilesPack): what the person chose about a new archive – its
//! name, its kind, a password, the size of its parts – and what is wrong with it. Pure data: the
//! dialog is `view::packing`, the work `fs::archive::pack`.

use crate::action::{Effect, Target};
use crate::fs::archive::{How, PackFormat};
use crate::fs::{check_name, Loc};
use crate::model::{Dialog, JobKind, State};
use ultar_ui::event::ActionKind;

const MB: u64 = 1 << 20;

/// Bytes of a part to choose from: one file, for a mail, a CD, a small stick, and just below the
/// 4 GB that a file on a FAT32 drive can have.
pub const PARTS: [Option<u64>; 5] = [
    None,
    Some(100 * MB),
    Some(700 * MB),
    Some(1024 * MB),
    Some(4095 * MB),
];

/// A field of the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// The archive's name.
    Name,
    /// Its kind.
    Format,
    /// Its password.
    Password,
    /// The password again.
    Repeat,
    /// The size of its parts.
    Part,
}

/// A ZIP gets a password that not every program can open it with.
const LETTERS: &str = "files.pack.letters";

/// The question as it is filled in.
#[derive(Clone, PartialEq, Eq)]
pub struct Packing {
    /// What goes in.
    pub items: Vec<Loc>,
    /// The folder the archive is made in.
    pub folder: Loc,
    /// Its name without the ending.
    pub name: String,
    /// Its kind.
    pub format: PackFormat,
    /// The password; empty: none.
    pub password: String,
    /// The password typed again.
    pub repeat: String,
    /// The size of its parts: an index of [`PARTS`].
    pub part: usize,
    /// The field that cannot stay as it is, and why (i18n key).
    pub wrong: Option<(Field, &'static str)>,
}

impl std::fmt::Debug for Packing {
    /// What the dialog shows besides the texts typed into it: a change of this builds it again,
    /// and a password reaches no log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (format, part, wrong) = (self.format, self.part, self.wrong);
        write!(
            f,
            "{} items {format:?} part={part} {wrong:?}",
            self.items.len()
        )
    }
}

impl Packing {
    /// The question about `items`, for an archive called `name` in `folder`.
    pub fn new(items: Vec<Loc>, folder: Loc, name: String) -> Packing {
        Packing {
            items,
            folder,
            name,
            format: PackFormat::default(),
            password: String::new(),
            repeat: String::new(),
            part: 0,
            wrong: None,
        }
    }

    /// The text of `field` changed.
    pub fn typed(&mut self, field: Field, text: &str) {
        let place = match field {
            Field::Name => &mut self.name,
            Field::Password => &mut self.password,
            Field::Repeat => &mut self.repeat,
            Field::Format | Field::Part => return,
        };
        *place = text.to_owned();
    }

    /// What is wrong with it.
    fn fault(&self) -> Option<(Field, &'static str)> {
        // the longest name on the way: hidden, and as a part of it
        let longest = format!(".{}{}.001.part", self.name.trim(), self.format.ending());
        if self.name.trim().is_empty() || check_name(&longest).is_err() {
            return Some((Field::Name, "files.error.bad_name"));
        }
        if self.format.locks() && self.password != self.repeat {
            return Some((Field::Repeat, "files.pack.differ"));
        }
        // said once: other programs disagree about the letters of a ZIP's password
        let odd = self.format == PackFormat::Zip && !self.password.is_ascii();
        let said = self.wrong.is_some_and(|(_, why)| why == LETTERS);
        (odd && !said).then_some((Field::Repeat, LETTERS))
    }

    /// How it is packed.
    fn how(&self) -> How {
        let locked = self.format.locks() && !self.password.is_empty();
        How {
            format: self.format,
            password: locked.then(|| self.password.clone()),
            part: PARTS.get(self.part).copied().flatten(),
        }
    }
}

/// "Pack": the job, or the field that keeps it from starting.
fn go(s: &mut State) -> Vec<Effect> {
    let Some(Dialog::Pack(p)) = &mut s.dialog else {
        return Vec::new();
    };
    p.wrong = p.fault();
    if p.wrong.is_some() {
        return Vec::new();
    }
    let name = format!("{}{}", p.name.trim(), p.format.ending());
    let job = JobKind::Pack(p.items.clone(), p.folder.clone(), name, p.how());
    s.dialog = None;
    vec![Effect::Job(job)]
}

/// Clicks and keys in the question; `None`: the action is not about it.
pub fn action(s: &mut State, target: &Target, kind: &ActionKind) -> Option<Vec<Effect>> {
    let Some(Dialog::Pack(p)) = &mut s.dialog else {
        return None;
    };
    match (target, kind) {
        (Target::Pack(Field::Format), ActionKind::Selected(i)) => {
            p.format = PackFormat::ALL.get(*i).copied().unwrap_or_default();
            p.wrong = None;
        }
        (Target::Pack(Field::Part), ActionKind::Selected(i)) => p.part = *i,
        (Target::DialogOk, ActionKind::Activated) | (Target::Pack(_), ActionKind::Submitted) => {
            return Some(go(s));
        }
        (Target::Pack(_), _) => {}
        _ => return None,
    }
    Some(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::AreaId;

    fn asked() -> State {
        let root = Loc::root(AreaId::Documents);
        let mut s = State::new(vec![AreaId::Documents], true, root.clone());
        let items = vec![root.child("a.txt").unwrap()];
        s.dialog = Some(Dialog::Pack(Box::new(Packing::new(
            items,
            root,
            "a.txt".into(),
        ))));
        s
    }

    fn typed(s: &mut State, field: Field, text: &str) {
        let Some(Dialog::Pack(p)) = &mut s.dialog else {
            panic!("no question");
        };
        p.typed(field, text);
    }

    fn click(s: &mut State, target: Target, kind: ActionKind) -> Vec<Effect> {
        action(s, &target, &kind).expect("about the question")
    }

    #[test]
    fn a_password_is_asked_for_twice_and_reaches_no_log() {
        let mut s = asked();
        typed(&mut s, Field::Password, "geheim 1");
        assert!(!format!("{:?}", s.dialog).contains("geheim"));
        assert!(click(&mut s, Target::DialogOk, ActionKind::Activated).is_empty());
        let shown = format!("{:?}", s.dialog);
        assert!(
            shown.contains("files.pack.differ") && shown.contains("Repeat"),
            "{shown}"
        );
        typed(&mut s, Field::Repeat, "geheim 1");
        let effects = click(&mut s, Target::Pack(Field::Repeat), ActionKind::Submitted);
        let [Effect::Job(JobKind::Pack(items, _, name, how))] = effects.as_slice() else {
            panic!("{effects:?}");
        };
        assert_eq!((items.len(), name.as_str()), (1, "a.txt.zip"));
        assert_eq!(how.password.as_deref(), Some("geheim 1"));
        assert!(!format!("{effects:?}").contains("geheim") && s.dialog.is_none());
    }

    /// `unzip`, 7-Zip and Windows read other letters than English ones differently in a ZIP: said
    /// once, then it is the person's choice. 7z has one rule for all.
    #[test]
    fn a_zip_with_a_password_of_other_letters_says_so_once() {
        for (format, stops) in [(0, 1), (1, 0)] {
            let mut s = asked();
            let kind = Target::Pack(Field::Format);
            click(&mut s, kind, ActionKind::Selected(format));
            typed(&mut s, Field::Password, "كلمة 1");
            typed(&mut s, Field::Repeat, "كلمة 1");
            for _ in 0..stops {
                assert!(click(&mut s, Target::DialogOk, ActionKind::Activated).is_empty());
                assert!(format!("{:?}", s.dialog).contains(LETTERS));
            }
            assert_eq!(
                click(&mut s, Target::DialogOk, ActionKind::Activated).len(),
                1
            );
        }
    }

    #[test]
    fn a_kind_without_passwords_asks_for_none() {
        let mut s = asked();
        typed(&mut s, Field::Password, "x");
        let kind = |i| (Target::Pack(Field::Format), ActionKind::Selected(i));
        let (target, chosen) = kind(2);
        click(&mut s, target, chosen);
        click(&mut s, Target::Pack(Field::Part), ActionKind::Selected(1));
        typed(&mut s, Field::Name, " Reise ");
        let effects = click(&mut s, Target::DialogOk, ActionKind::Activated);
        let [Effect::Job(JobKind::Pack(_, _, name, how))] = effects.as_slice() else {
            panic!("{effects:?}");
        };
        assert_eq!(name, "Reise.tar.zst");
        let (password, part) = (how.password.is_none(), how.part);
        assert_eq!(
            (how.format, password, part),
            (PackFormat::TarZst, true, PARTS[1])
        );
    }

    #[test]
    fn a_name_that_cannot_be_is_said_at_the_field() {
        for name in ["", "  ", "a/b", &"ü".repeat(125)] {
            let mut s = asked();
            typed(&mut s, Field::Name, name);
            assert!(click(&mut s, Target::DialogOk, ActionKind::Activated).is_empty());
            let Some(Dialog::Pack(p)) = &s.dialog else {
                panic!("the question is gone");
            };
            assert_eq!(
                p.wrong,
                Some((Field::Name, "files.error.bad_name")),
                "{name}"
            );
        }
    }
}
