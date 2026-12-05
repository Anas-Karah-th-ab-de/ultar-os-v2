//! A confirmation counts for one action only: the system dialog answers with a grant bound to
//! the digest of exactly the action it showed ([`ActionSubject`](ultar_bus::messages::sysdialog::ActionSubject));
//! before that action runs the helper checks the digest of what it is about to do against it,
//! spends the grant's nonce (once) and refuses a grant that is older than the question or older
//! than a minute. The check itself is shared with the launcher:
//! [`ultar_bus::messages::sysdialog::grant`].

pub use ultar_bus::messages::sysdialog::grant::{now_ms, Ledger, Refusal, CLOCK_SLACK_MS};

/// The helper's ledger (one per process: a grant is spent once, whichever request holds it).
pub fn ledger() -> &'static Ledger {
    static LEDGER: Ledger = Ledger::new();
    &LEDGER
}
