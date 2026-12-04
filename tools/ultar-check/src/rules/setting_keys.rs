//! Rule `setting-keys` (UI plan rule R1): a settings key is read only in the crate of its
//! model. A string literal that starts with a key area owned by a model crate (`appearance.`
//! → `platform/ultar-look`) fails anywhere else – the settings service that declares and
//! derives the keys and test code excepted. Panels that show settingsd's rows take the keys
//! from the service's data, not from literals; programs name the keys by the model's
//! constants (`ultar_look::keys`).

use super::Rule;
use crate::finding::{excerpt, Finding, Message};
use crate::msg::Key;
use crate::scan::{SourceFile, TokenKind};

/// The settings service: declares every key, derives some (`appearance.theme.effective`).
const SERVICE: &str = "system/core/ultar-settingsd/";

/// Key areas and the model crate that alone reads them.
const OWNERS: [(&str, &str); 1] = [("appearance.", "platform/ultar-look/")];

/// Developer tooling (this checker's own fixtures among it).
const EXEMPT_PREFIXES: [&str; 1] = ["tools/"];

/// Flags key literals of an owned area outside its model crate.
pub fn check(files: &[SourceFile]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for file in files
        .iter()
        .filter(|f| !f.is_under(&EXEMPT_PREFIXES) && !f.is_under(&[SERVICE]))
    {
        for token in &file.code {
            if token.kind != TokenKind::Str || token.in_test {
                continue;
            }
            let owner = OWNERS
                .iter()
                .find(|(area, _)| token.text.starts_with(area));
            let Some((_, model)) = owner.filter(|(_, model)| !file.is_under(&[model])) else {
                continue;
            };
            let message = Message::new(
                Key::SettingKeyOutside,
                &[excerpt(&token.text), (*model).to_owned()],
            );
            findings.push(Finding::error(
                Rule::SettingKeys,
                &file.path,
                token.line,
                message,
            ));
        }
    }
    findings
}
