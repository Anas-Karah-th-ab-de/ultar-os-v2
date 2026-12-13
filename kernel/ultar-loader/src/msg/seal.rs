//! Console lines of the sealed data key (VS-1, `sealfw.rs`), German and English on one line like the
//! loader's other messages: the firmware console has no language of the installation yet.

/// The enrolment record could not be zeroed after sealing.
pub const NOT_CLEARED: &str =
    "Ultar: enrolment record not cleared / Einrichtungsdaten nicht gelöscht\r\n";
/// An enrolment record but no TPM.
pub const NO_TPM: &str =
    "Ultar: kein TPM – Schlüssel nicht versiegelt / no TPM – key not sealed\r\n";
/// The key was sealed (first start after installation or a new PIN).
pub const SEALED: &str = "Ultar: Datenschlüssel im TPM versiegelt / data key sealed in the TPM\r\n";
/// Sealing failed (the record is zeroed anyway).
pub const SEAL_FAILED: &str = "Ultar: TPM-Versiegelung fehlgeschlagen / TPM sealing failed\r\n";
/// The PCRs differ from the sealed policy.
pub const CHANGED: &str = "Ultar: Startkette geändert – Wiederherstellungsschlüssel nötig / start chain changed – recovery key needed\r\n";
/// A switch on the start partition weakens the kernel (SA-3 N-02): the key stays sealed.
pub const SWITCHES: &str = "Ultar: Schutz abschwächender Schalter auf der Startpartition – Wiederherstellungsschlüssel nötig / a switch on the start partition weakens the protection – recovery key needed\r\n";
/// Dictionary-attack lockout.
pub const LOCKED: &str = "Ultar: TPM gesperrt (zu viele falsche PINs) / TPM locked out\r\n";
/// Three wrong PINs or Escape.
pub const WRONG_PIN: &str = "Ultar: PIN nicht angenommen / PIN not accepted\r\n";
/// Any other TPM error.
pub const FAILED: &str = "Ultar: TPM-Fehler / TPM error\r\n";
/// `MemoryOverwriteRequestControl` could not be set.
pub const NO_MOR: &str = "Ultar: MOR nicht gesetzt / memory overwrite request not set\r\n";
/// First PIN prompt.
pub const PIN: &str = "\r\nUltar – PIN: ";
/// Prompt after a wrong PIN; `0` is replaced by the tries left.
pub const AGAIN: [u8; 41] = *b"\r\nPIN falsch / wrong PIN (0 left) - PIN: ";
