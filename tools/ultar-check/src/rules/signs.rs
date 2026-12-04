//! Rule `signs`: a security sign never lies (UI plan §5 rule R8). The colour role
//! `ColorRole::Protected` – the green of the security frame, the shield and "encrypted" – is
//! drawn only by the compositor, the shells and the security page of Settings, from the
//! system's own state. Anywhere else (an app, a widget of the toolkit) it is an error: an app
//! that could paint it could fake a sign of the system.

use super::Rule;
use crate::finding::{Finding, Message};
use crate::msg::Key;
use crate::scan::{ident_at, path_sep_at, SourceFile};

/// Where the protected colour may be named: the compositor, the desktop and phone shells
/// with their lock screen, the toolkit's own tokens and its theme packs (which refuse it),
/// and the security page of Settings.
pub const ALLOWED_PREFIXES: [&str; 7] = [
    "platform/ultar-compositor/",
    "platform/ultar-desktop/",
    "platform/ultar-mobile/",
    "platform/ultar-ui/src/tokens.rs",
    "platform/ultar-ui/src/pack.rs",
    "apps/ultar-settings/src/view/security",
    "tools/",
];

/// Flags `ColorRole::Protected` outside [`ALLOWED_PREFIXES`] (tests included: a test of an
/// app has no business with it either – the toolkit's tests are in `platform/ultar-ui/tests`).
pub fn check(files: &[SourceFile]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for file in files.iter().filter(|f| !f.is_under(&ALLOWED_PREFIXES)) {
        if file.is_under(&["platform/ultar-ui/tests/"]) {
            continue;
        }
        let tokens = &file.code;
        for i in 0..tokens.len() {
            let named = ident_at(tokens, i, "ColorRole")
                && path_sep_at(tokens, i + 1)
                && ident_at(tokens, i + 3, "Protected");
            if named {
                let message = Message::new(Key::ProtectedColour, std::slice::from_ref(&file.path));
                findings.push(Finding::error(
                    Rule::Signs,
                    &file.path,
                    tokens[i].line,
                    message,
                ));
            }
        }
    }
    findings
}
