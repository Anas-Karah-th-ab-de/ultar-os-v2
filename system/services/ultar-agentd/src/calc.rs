//! The tool `calculate`: exact arithmetic for the helper, so that a model never guesses a number.
//! The work is done by fend-core (MIT, github.com/printfn/fend, `#![forbid(unsafe_code)]`, no
//! dependencies): numbers of any length, fractions, percent, units (km → mi, °C → °F, GiB → MB),
//! number systems, dates. It reaches nothing outside this process: no exchange rates (no
//! handler is set, so currencies are refused), no random numbers, no clock.

use std::time::{Duration, Instant};

/// Longest expression the tool takes, in bytes.
pub const MAX_EXPRESSION: usize = 400;
/// Longest answer it gives, in characters; a longer one is cut and says so.
pub const MAX_ANSWER: usize = 400;
/// How long one calculation may run before it is stopped.
pub const TIME: Duration = Duration::from_millis(250);

/// Stops fend when the time is up.
struct Deadline(Instant);

impl fend_core::Interrupt for Deadline {
    fn should_interrupt(&self) -> bool {
        Instant::now() >= self.0
    }
}

/// Calculates `expression`: the result as text, or why it could not.
pub fn calculate(expression: &str) -> Result<String, String> {
    let expression = expression.trim();
    if expression.is_empty() {
        return Err("give the expression to calculate, e.g. 17.5% of 2400".to_owned());
    }
    if expression.len() > MAX_EXPRESSION {
        return Err(format!(
            "the expression is longer than {MAX_EXPRESSION} bytes"
        ));
    }
    let mut context = fend_core::Context::new();
    let deadline = Deadline(Instant::now() + TIME);
    let result = fend_core::evaluate_with_interrupt(&normal(expression), &mut context, &deadline)
        .map_err(|why| {
        if why == "interrupted" || Instant::now() >= deadline.0 {
            "the calculation takes too long".to_owned()
        } else {
            cut(&why)
        }
    })?;
    let answer = result.get_main_result();
    if answer.is_empty() {
        return Err("the expression has no result".to_owned());
    }
    Ok(cut(answer))
}

/// Writes the signs people type for arithmetic (and Arabic-Indic digits) the way fend reads them.
fn normal(expression: &str) -> String {
    expression
        .chars()
        .map(|c| match c {
            '×' => '*',
            '÷' => '/',
            '−' | '–' => '-',
            '٫' => '.',
            '٬' => ',',
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
            other => other,
        })
        .collect()
}

/// At most [`MAX_ANSWER`] characters.
fn cut(text: &str) -> String {
    if text.chars().count() <= MAX_ANSWER {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(MAX_ANSWER).collect();
    short.push_str(" … (cut)");
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_is_exact() {
        assert_eq!(calculate("0.1 + 0.2").unwrap(), "0.3");
        assert_eq!(calculate("17.5% of 2400").unwrap(), "420");
        assert_eq!(
            calculate("123456789 * 987654321").unwrap(),
            "121932631112635269"
        );
        assert_eq!(calculate("1/3 * 3").unwrap(), "1");
    }

    #[test]
    fn signs_and_digits_people_type() {
        assert_eq!(calculate("12 × 3 ÷ 4 − 1").unwrap(), "8");
        assert_eq!(calculate("٢٥ × ٤").unwrap(), "100");
    }

    #[test]
    fn units_and_number_systems() {
        assert_eq!(calculate("5 km to m").unwrap(), "5000 m");
        assert_eq!(calculate("0xff to decimal").unwrap(), "255");
        assert!(calculate("100 °C to °F").unwrap().starts_with("212"));
    }

    #[test]
    fn nothing_outside_the_process() {
        // no exchange rates, no random numbers
        assert!(calculate("10 USD to EUR").is_err());
        assert!(calculate("roll d6").is_err());
    }

    #[test]
    fn bounded_in_size_and_time() {
        assert!(calculate("").is_err());
        assert!(calculate(&"1+".repeat(300)).is_err());
        let started = Instant::now();
        let huge = calculate("10^1000");
        assert!(huge.unwrap().ends_with("(cut)"));
        let slow = calculate("(10^10^7)!");
        assert!(slow.is_err(), "{slow:?}");
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_wrong_expression_says_why() {
        let why = calculate("2 +* 3").unwrap_err();
        assert!(!why.is_empty() && why.chars().count() <= MAX_ANSWER + 8);
    }
}
