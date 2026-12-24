//! How much the person's own key of the cloud model was used and may be used (draft board
//! *AssistantCloudLimits*, OFFEN-PLAN 5.8): the requests of today and the tokens of this month,
//! each with the most allowed. The service counts and refuses beyond a limit
//! (`ultar-llm-cloud` `usage.rs`); the bought helper key is counted apart, without a limit.

use super::{k, Cx};
use crate::action::Act;
use ultar_bus::messages::llm_cloud::CloudState;
use ultar_i18n::numbers::format_uint;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{InfoBar, Label, Row, Select, Text, Tone};

/// The limits offered for the requests of a day (0: none).
pub const REQUESTS: [u32; 5] = [100, 500, 1_000, 5_000, 0];
/// The limits offered for the tokens of a month (0: none).
pub const TOKENS: [u64; 5] = [1_000_000, 5_000_000, 20_000_000, 100_000_000, 0];

/// The limits to choose from: those offered, and the one in use when it is another.
pub fn choices<T: Copy + PartialEq>(offered: &[T], now: T) -> Vec<T> {
    let mut all = offered.to_vec();
    if !all.contains(&now) {
        all.insert(0, now);
    }
    all
}

/// Which limit is reached (`None`: neither), as the text that says until when.
pub fn reached(cloud: &CloudState) -> Option<&'static str> {
    let (used, most) = (cloud.usage, cloud.limits);
    let tokens = used
        .month_input_tokens
        .saturating_add(used.month_output_tokens);
    if most.month_tokens > 0 && tokens >= most.month_tokens {
        return Some("app.settings.cloud.limit.reached.month");
    }
    let day = most.day_requests > 0 && used.day_requests >= most.day_requests;
    day.then_some("app.settings.cloud.limit.reached.day")
}

/// "12 of at most 500", or "12 · no limit".
fn used(cx: &Cx<'_>, used: u64, most: u64) -> Label {
    let lang = cx.tr.lang();
    let used = format_uint(used, lang);
    match most {
        0 => Label::key_with("app.settings.cloud.limit.used", &[("used", &used)]),
        most => {
            let most = format_uint(most, lang);
            let args = [("used", used.as_str()), ("most", most.as_str())];
            Label::key_with("app.settings.cloud.limit.of", &args)
        }
    }
}

fn limit(
    cx: &mut Cx<'_>,
    card: NodeId,
    (title, sub): (&str, Label),
    (offered, now): (Vec<u64>, u64),
    act: Act,
) -> Result<(), UiError> {
    let row = cx.ui.add(card, Row::new(k(title)).sublabel(sub))?;
    let lang = cx.tr.lang();
    let word = |n: &u64| match *n {
        0 => k("app.settings.cloud.limit.none"),
        n => Label::data(&format_uint(n, lang)),
    };
    let options = offered.iter().map(word).collect();
    let chosen = offered.iter().position(|n| *n == now).unwrap_or(0);
    let name = k("app.settings.cloud.limit.choose");
    cx.act(row, Select::new(name, options).selected(chosen), act)?;
    Ok(())
}

/// The rows of the cloud-model card, while a key of the person's own is stored; the line for
/// the bought helper key once it was used.
pub(crate) fn rows(cx: &mut Cx<'_>, card: NodeId, cloud: &CloudState) -> Result<(), UiError> {
    let (usage, most) = (cloud.usage, cloud.limits);
    if cloud.configured {
        let today = used(cx, usage.day_requests.into(), most.day_requests.into());
        let offered = choices(&REQUESTS, most.day_requests);
        let offered: Vec<u64> = offered.into_iter().map(u64::from).collect();
        let title = "app.settings.cloud.limit.requests";
        let now = most.day_requests.into();
        limit(cx, card, (title, today), (offered, now), Act::CloudRequests)?;
        let tokens = usage
            .month_input_tokens
            .saturating_add(usage.month_output_tokens);
        let month = used(cx, tokens, most.month_tokens);
        let offered = choices(&TOKENS, most.month_tokens);
        let title = "app.settings.cloud.limit.tokens";
        let now = most.month_tokens;
        limit(cx, card, (title, month), (offered, now), Act::CloudTokens)?;
    }
    if usage.month_helper_requests > 0 {
        let row = cx
            .ui
            .add(card, Row::new(k("app.settings.cloud.limit.helper")))?;
        let count = format_uint(usage.month_helper_requests.into(), cx.tr.lang());
        cx.ui.add(row, Text::new(Label::data(&count)))?;
    }
    Ok(())
}

/// Above the card: a limit is reached (nothing otherwise).
pub(crate) fn notice(
    cx: &mut Cx<'_>,
    content: NodeId,
    cloud: &CloudState,
) -> Result<(), UiError> {
    let Some(until) = reached(cloud).filter(|_| cloud.configured) else {
        return Ok(());
    };
    let bar = InfoBar::new(Tone::Warning, k("app.settings.cloud.limit.reached"));
    cx.ui.add(content, bar.message(k(until))).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::llm_cloud::{Limits, Usage};

    #[test]
    fn a_limit_is_reached_at_its_number_and_never_without_one() {
        let mut cloud = CloudState::default();
        assert_eq!(reached(&cloud), None);
        cloud.limits = Limits {
            day_requests: 10,
            month_tokens: 100,
        };
        cloud.usage = Usage {
            day_requests: 9,
            month_input_tokens: 60,
            month_output_tokens: 39,
            ..Usage::default()
        };
        assert_eq!(reached(&cloud), None);
        cloud.usage.day_requests = 10;
        assert!(reached(&cloud).is_some_and(|k| k.ends_with(".day")));
        cloud.usage.month_output_tokens = 40;
        assert!(reached(&cloud).is_some_and(|k| k.ends_with(".month")));
        cloud.limits = Limits {
            day_requests: 0,
            month_tokens: 0,
        };
        assert_eq!(reached(&cloud), None, "no limit");
    }

    #[test]
    fn the_limit_in_use_is_always_among_the_choices() {
        assert_eq!(choices(&REQUESTS, 500), REQUESTS);
        assert_eq!(choices(&REQUESTS, 42)[0], 42);
        assert_eq!(choices(&TOKENS, 0), TOKENS);
    }
}
