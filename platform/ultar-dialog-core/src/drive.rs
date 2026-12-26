//! The password of an encrypted drive (`sysdialog.drive_password`, asked by the drive service;
//! OFFEN-PLAN 9.9b): typed once to open a drive, twice for a new one. What was typed goes to the
//! service with the answer. The dialog itself only sees to it that a new password is long
//! enough and the same both times – a slip would lock the person out of their own drive.
//!
//! And what the drives are called that other questions name ([`crate::shown`]).

use super::{shown, Answer, DialogEffect, Dialogs, Question};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DriveSecret, MIN_PASSWORD};

/// The one caller that may ask for a drive's password: the drive service.
pub const DRIVE_SERVICE: &str = "system.volumed";

/// Why a new password was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveProblem {
    /// Fewer than [`MIN_PASSWORD`] characters.
    Short,
    /// The two entries differ.
    Different,
}

impl Dialogs {
    /// What the shown question wants a drive's password for; `None`: another question.
    pub fn drive_password_wanted(&self) -> Option<DriveSecret> {
        match self.current().map(|e| &e.question) {
            Some(Question::DrivePassword(AskDrivePassword { purpose, .. })) => Some(*purpose),
            _ => None,
        }
    }

    /// The person confirmed: `first` was typed, `second` is its repetition (asked for a new
    /// password only). Nothing typed is no answer; a problem stays with the question
    /// ([`Dialogs::drive_problem`]).
    pub fn submit_drive_password(&mut self, first: Secret, second: &Secret) -> Vec<DialogEffect> {
        let Some(purpose) = self.drive_password_wanted() else {
            return Vec::new();
        };
        if first.is_empty() {
            return Vec::new();
        }
        let problem = match purpose {
            DriveSecret::Open | DriveSecret::Again => None,
            DriveSecret::New if first.expose().chars().count() < MIN_PASSWORD => {
                Some(DriveProblem::Short)
            }
            DriveSecret::New if first != *second => Some(DriveProblem::Different),
            DriveSecret::New => None,
        };
        match problem {
            Some(problem) => {
                let times = self.drive_problem.map_or(0, |(_, n)| n);
                self.drive_problem = Some((problem, times + 1));
                Vec::new()
            }
            None => self.answer(Answer::DrivePassword(Some(first))),
        }
    }

    /// What the drive service told of the drives. `true`: the question on the screen names one
    /// that is another one now, so its words are made anew.
    pub fn drives_are(&mut self, told: VolumesState) -> bool {
        let before = std::mem::replace(&mut self.drives, told);
        let subject = match self.current().map(|e| &e.question) {
            Some(Question::Consent(ask)) => Some(&ask.subject),
            Some(Question::Authenticate(ask)) => ask.subject.as_ref(),
            _ => None,
        };
        subject.is_some_and(|s| shown::on_drives(s, &before) != shown::on_drives(s, &self.drives))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::sysdialog::{ActionSubject, Authenticate, ANSWER_WITHIN_MS};
    use ultar_bus::messages::volumes::Mounted;

    fn ask(d: &mut Dialogs, id: u64, purpose: DriveSecret) {
        let question = AskDrivePassword {
            drive: "صور الرحلة".to_owned(),
            purpose,
            ..AskDrivePassword::default()
        };
        d.ask(id, Question::DrivePassword(question), 0);
    }

    fn secret(text: &str) -> Secret {
        Secret::new(text.to_owned())
    }

    fn replied(id: u64, text: Option<&str>) -> Vec<DialogEffect> {
        vec![DialogEffect::Reply(
            id,
            Answer::DrivePassword(text.map(secret)),
        )]
    }

    #[test]
    fn a_drive_is_opened_with_what_was_typed_once() {
        let mut d = Dialogs::default();
        ask(&mut d, 1, DriveSecret::Open);
        assert_eq!(d.drive_password_wanted(), Some(DriveSecret::Open));
        let nothing = d.submit_drive_password(secret(""), &secret(""));
        assert_eq!(nothing, Vec::new(), "nothing typed is no answer");
        // an old drive may have a short password
        let effects = d.submit_drive_password(secret("kurz"), &secret(""));
        assert_eq!(effects, replied(1, Some("kurz")));
        ask(&mut d, 2, DriveSecret::Again);
        assert_eq!(d.dismiss(), replied(2, None), "cancelled");
        ask(&mut d, 3, DriveSecret::Open);
        assert_eq!(d.tick(ANSWER_WITHIN_MS), replied(3, None), "nobody there");
    }

    #[test]
    fn a_new_password_is_long_enough_and_typed_twice() {
        let mut d = Dialogs::default();
        ask(&mut d, 1, DriveSecret::New);
        for (first, second, problem) in [
            ("kurz", "kurz", DriveProblem::Short),
            // characters count, not bytes
            ("كلمةسرّ", "كلمةسرّ", DriveProblem::Short),
            ("lang genug", "lang genuk", DriveProblem::Different),
            ("lang genug", "", DriveProblem::Different),
        ] {
            let times = d.drive_problem.map_or(0, |p| p.1);
            let effects = d.submit_drive_password(secret(first), &secret(second));
            assert_eq!(effects, Vec::new(), "{first} / {second}");
            assert_eq!(d.drive_problem, Some((problem, times + 1)));
        }
        let effects = d.submit_drive_password(secret("lang genug"), &secret("lang genug"));
        assert_eq!(effects, replied(1, Some("lang genug")));
        assert_eq!(
            d.drive_problem, None,
            "nothing of it stays for the next question"
        );
        // a password typed for another question is no answer to it
        d.ask(2, Question::Forget(Default::default()), 0);
        let nothing = d.submit_drive_password(secret("x"), &secret("x"));
        assert_eq!(nothing, Vec::new());
    }

    /// The question may be there before the drive service said a word. When it does, the words
    /// are made anew – and only then: a dialog that is built again loses what was typed.
    #[test]
    fn a_question_is_said_anew_only_when_its_own_drive_is_another_one() {
        let drive = |folder: &str, label: &str| Mounted {
            id: format!("kern:{folder}"),
            uri: format!("file:///media/{folder}"),
            label: label.into(),
            ..Mounted::default()
        };
        let told = |drives: &[Mounted]| VolumesState {
            mounted: drives.to_vec(),
            ..VolumesState::default()
        };
        let (own, other) = (drive("usb0-2048", "FOTOS"), drive("usb1-2048", "MUSIK"));
        let subject = |name: &str, value: &str| ActionSubject::new("t", &[(name, value)]);
        // a flow that is kept names the drives of its steps
        let steps = serde_json::to_string(&[subject("drive", "kern:usb0-2048")]).unwrap();
        let flow = ActionSubject::new("flow_save", &[("steps", &steps)]);
        for subject in [
            subject("place", "files://removable/usb0-2048/a.docx"),
            subject("file", "files://removable/usb0-2048/setup.exe"),
            subject("drive", "kern:usb0-2048"),
            flow,
        ] {
            let mut d = Dialogs::default();
            let ask = Authenticate {
                app_id: "a".into(),
                app_name: "a".into(),
                action: ultar_bus::Text::key("x"),
                subject: Some(subject),
            };
            d.ask(1, Question::Authenticate(ask), 0);
            assert!(!d.drives_are(told(std::slice::from_ref(&other))), "not its");
            assert!(d.drives_are(told(&[other.clone(), own.clone()])));
            assert!(!d.drives_are(told(std::slice::from_ref(&own))), "the same");
            assert!(d.drives_are(told(&[drive("usb0-2048", "ANDERER")])));
            assert!(d.drives_are(told(&[])), "pulled out");
        }
        // nothing on a drive is asked about
        let mut d = Dialogs::default();
        assert!(!d.drives_are(told(std::slice::from_ref(&own))));
        ask(&mut d, 1, DriveSecret::Open);
        assert!(!d.drives_are(told(&[])));
        assert_eq!(d.drives, told(&[]));
    }
}
