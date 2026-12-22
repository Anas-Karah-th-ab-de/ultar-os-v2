//! State of Settings › Assistant › Routines (board *HelperFlows*, OFFEN-PLAN 5.10).

use ultar_bus::messages::agent_flows::{FlowInfo, FlowList, FlowTrigger};
use ultar_bus::Text;

/// The four triggers of the dialog "New routine", in the order of the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TriggerKind {
    /// At a time: every day at a minute, or every so many minutes.
    #[default]
    Time,
    /// A new file in a folder the person chose.
    Folder,
    /// A drive put in, a paired device in reach.
    Device,
    /// A new message (shown with a warning).
    Message,
}

/// The triggers in the order of the radio group.
pub const TRIGGERS: [TriggerKind; 4] = [
    TriggerKind::Time,
    TriggerKind::Folder,
    TriggerKind::Device,
    TriggerKind::Message,
];

/// What the dialog "New routine" holds so far.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Draft {
    /// The chosen trigger.
    pub trigger: TriggerKind,
    /// The watched folder: the folder watch's id and the name the person saw.
    pub folder: Option<(String, String)>,
}

/// What the page knows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlowsView {
    /// The routines (`None`: the helper does not answer).
    pub list: Option<FlowList>,
    /// Why it does not.
    pub error: Option<Text>,
    /// The dialog "New routine".
    pub draft: Draft,
    /// The ticket of the picker opened to choose the folder.
    pub pick: Option<String>,
}

impl FlowsView {
    /// The routines in the order shown.
    pub fn flows(&self) -> &[FlowInfo] {
        self.list.as_ref().map_or(&[], |l| l.flows.as_slice())
    }
}

/// "07:30" as a minute of the day, "15m" / "2h" as minutes between runs: the time trigger the
/// person typed (`None`: neither).
pub fn time_trigger(text: &str) -> Option<FlowTrigger> {
    let text = text.trim().to_lowercase();
    if let Some((h, m)) = text.split_once(':') {
        let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
        return (h < 24 && m < 60).then_some(FlowTrigger::Daily { minute: h * 60 + m });
    }
    let unit = text.chars().last()?;
    let n: u32 = text[..text.len() - unit.len_utf8()].trim().parse().ok()?;
    let minutes = match unit {
        'm' | 'د' => n,
        'h' | 'س' => n.checked_mul(60)?,
        _ => return None,
    };
    (5..=7 * 24 * 60)
        .contains(&minutes)
        .then_some(FlowTrigger::Every { minutes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_a_minute_of_the_day_or_minutes_between_runs() {
        assert_eq!(
            time_trigger("07:30"),
            Some(FlowTrigger::Daily { minute: 450 })
        );
        assert_eq!(
            time_trigger(" 7:05 "),
            Some(FlowTrigger::Daily { minute: 425 })
        );
        assert_eq!(
            time_trigger("15m"),
            Some(FlowTrigger::Every { minutes: 15 })
        );
        assert_eq!(
            time_trigger("2h"),
            Some(FlowTrigger::Every { minutes: 120 })
        );
        assert_eq!(
            time_trigger("2س"),
            Some(FlowTrigger::Every { minutes: 120 })
        );
        for bad in ["", "24:00", "7:60", "4m", "8d", "x", ":", "h", "99999h"] {
            assert_eq!(time_trigger(bad), None, "{bad}");
        }
    }
}
