//! The spelling check of the apps that write text (F7): the editor, documents and tables. From
//! the caret on it goes once round the whole document; every word the dictionaries
//! (`ultar_office::spell`) do not know is asked about – take a suggestion, let this one stand, let
//! the word stand everywhere in this document, or close.
//!
//! | Module | |
//! |---|---|
//! | [`round`] | the way through the texts of a document, and the word asked about |
//! | [`question`] | the question in the window and what the person answers |
//!
//! The app keeps its text: it says which texts there are ([`Texts`]), selects the word that is
//! asked about and puts a suggestion in, as one undo step of its own. The dictionaries lie on the
//! device; no word leaves the app.

#![forbid(unsafe_code)]

pub mod i18n;
pub mod question;
pub mod round;

pub use question::Answer;
pub use round::{Place, Spelling, Step, Texts, Word};
