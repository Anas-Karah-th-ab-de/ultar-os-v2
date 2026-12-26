//! How much the person's own key of the cloud model was used and may be used (draft board
//! *AssistantCloudLimits*, OFFEN-PLAN 5.8), a card of its own under the one of the key: the requests
//! of today and the tokens of this month, each with the most allowed. The service counts and refuses
//! beyond a limit (`ultar-llm-cloud` `usage.rs`); the bought helper key is counted apart, without a
//! limit.

use super::{k, section, Cx};
use crate::action::Act;
use ultar_bus::messages::llm_cloud::CloudState;
use ultar_i18n::numbers::format_uint;
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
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
    row: Row,
    (offered, now): (Vec<u64>, u64),
    act: Act,
) -> Result<(), UiError> {
    let row = cx.ui.add(card, row)?;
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

/// Adds the card while there is something to count: a key of the person's own is stored, or the
/// bought helper key was used. Above it stands whether a limit is reached.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId, cloud: &CloudState) -> Result<(), UiError> {
    let (usage, most) = (cloud.usage, cloud.limits);
    let helper = usage.month_helper_requests;
    if !cloud.configured && helper == 0 {
        return Ok(());
    }
    if let Some(until) = reached(cloud).filter(|_| cloud.configured) {
        let bar = InfoBar::new(Tone::Warning, k("app.settings.cloud.limit.reached"));
        cx.ui.add(content, bar.message(k(until)))?;
    }
    let title = k("app.settings.cloud.limit.title");
    let (card, _) = section(cx.ui, content, Sizing::AUTO, title, None)?;
    if cloud.configured {
        let today = used(cx, usage.day_requests.into(), most.day_requests.into());
        let row = Row::new(k("app.settings.cloud.limit.requests")).sublabel(today);
        let offered = choices(&REQUESTS, most.day_requests);
        let offered = offered.into_iter().map(u64::from).collect();
        let now = most.day_requests.into();
        limit(cx, card, row, (offered, now), Act::CloudRequests)?;
        let tokens = usage
            .month_input_tokens
            .saturating_add(usage.month_output_tokens);
        let month = used(cx, tokens, most.month_tokens);
        let row = Row::new(k("app.settings.cloud.limit.tokens")).sublabel(month);
        let row = if helper == 0 { row.last() } else { row };
        let offered = (choices(&TOKENS, most.month_tokens), most.month_tokens);
        limit(cx, card, row, offered, Act::CloudTokens)?;
    }
    if helper > 0 {
        let row = Row::new(k("app.settings.cloud.limit.helper")).last();
        let row = cx.ui.add(card, row)?;
        let count = Label::data(&format_uint(helper.into(), cx.tr.lang()));
        let count = Text::new(count).color(ColorRole::TextMuted);
        cx.ui.add(row, count)?;
    }
    Ok(())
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
