//! Rule `effects`: "Ultar Klar" has no gradients, no glass/blur, no glow, and only one shadow –
//! the level "floating" of menus, dialogs, sheets and tooltips (UI plan §3.5, rule R9). The
//! toolkit (`platform/ultar-ui`) draws that level for its floating widgets and the compositor
//! for windows, both from `[shadow]` of `tokens.toml`. Anywhere else a call of a shadow, blur,
//! glow or gradient painter is an error: a surface that wants to float uses a toolkit widget.

use super::Rule;
use crate::finding::{Finding, Message};
use crate::msg::Key;
use crate::scan::{punct_at, SourceFile, TokenKind};

/// Where effects may be drawn: the toolkit, the compositor (window shadow) and the tools.
pub const ALLOWED_PREFIXES: [&str; 3] =
    ["platform/ultar-ui/", "platform/ultar-compositor/", "tools/"];

/// Method names that paint a shadow or glow.
const PAINTERS: [&str; 5] = [
    "shadow",
    "shadow_around",
    "soft_shadow",
    "glow",
    "drop_shadow",
];

/// Words of a name (`linear_gradient`, `gaussian_blur`) that always mean a forbidden effect.
const FORBIDDEN: [&str; 4] = ["gradient", "gradients", "blur", "blurred"];

/// Whether `name`, called as a method or function, paints an effect.
pub fn is_effect(name: &str, method: bool) -> bool {
    let lower = name.to_ascii_lowercase();
    (method && PAINTERS.contains(&lower.as_str()))
        || lower.split('_').any(|word| FORBIDDEN.contains(&word))
}

/// Flags effect calls outside [`ALLOWED_PREFIXES`] (test code excluded).
pub fn check(files: &[SourceFile]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for file in files.iter().filter(|f| !f.is_under(&ALLOWED_PREFIXES)) {
        let tokens = &file.code;
        for i in 0..tokens.len() {
            let token = &tokens[i];
            if token.kind != TokenKind::Ident || token.in_test || !punct_at(tokens, i + 1, '(') {
                continue;
            }
            let method = i > 0 && punct_at(tokens, i - 1, '.');
            let defines =
                i > 0 && tokens[i - 1].kind == TokenKind::Ident && tokens[i - 1].text == "fn";
            if !defines && is_effect(&token.text, method) {
                let message = Message::new(Key::Effect, std::slice::from_ref(&token.text));
                findings.push(Finding::error(
                    Rule::Effects,
                    &file.path,
                    token.line,
                    message,
                ));
            }
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(path: &str, code: &str) -> usize {
        check(&[SourceFile::parse(path, code)]).len()
    }

    #[test]
    fn effects_outside_the_toolkit_are_flagged() {
        let app = "apps/ultar-x/src/view.rs";
        assert_eq!(run(app, "fn f(p: &mut P) { p.shadow(r, None); }"), 1);
        assert_eq!(run(app, "fn f(c: &mut C) { c.soft_shadow(r, 4.0, k); }"), 1);
        assert_eq!(
            run(app, "fn f() { linear_gradient(a, b); gaussian_blur(x); }"),
            2
        );
        assert_eq!(
            run(app, "fn f() { let s = shadow(1); }"),
            0,
            "a free fn named shadow"
        );
        assert_eq!(
            run(app, "fn blur_radius() {}"),
            0,
            "a definition is not a call"
        );
        assert_eq!(
            run(app, "#[cfg(test)]\nmod t { fn f() { p.shadow(r, None); } }"),
            0
        );
    }

    #[test]
    fn the_toolkit_and_the_compositor_may() {
        let code = "fn f(p: &mut P) { p.shadow(r, None); g.blur(3); }";
        assert_eq!(run("platform/ultar-ui/src/widgets/menu.rs", code), 0);
        assert_eq!(run("platform/ultar-compositor/src/render.rs", code), 0);
        assert_eq!(run("platform/ultar-desktop/src/view/x.rs", code), 2);
    }
}
