//! The time zones by the names Windows programs write into invitations (`W. Europe Standard
//! Time`) and what stands before the name in others (`/mozilla.org/20050126_1/Europe/Berlin`).
//! The pairs are those of the Unicode CLDR (`windowsZones`, the entry for the whole zone).

use crate::zone::Zone;

const NAMES: [(&str, &str); 84] = [
    ("UTC", "UTC"),
    ("Greenwich Standard Time", "Atlantic/Reykjavik"),
    ("GMT Standard Time", "Europe/London"),
    ("W. Europe Standard Time", "Europe/Berlin"),
    ("Central Europe Standard Time", "Europe/Budapest"),
    ("Central European Standard Time", "Europe/Warsaw"),
    ("Romance Standard Time", "Europe/Paris"),
    ("Morocco Standard Time", "Africa/Casablanca"),
    ("W. Central Africa Standard Time", "Africa/Lagos"),
    ("Libya Standard Time", "Africa/Tripoli"),
    ("Egypt Standard Time", "Africa/Cairo"),
    ("Sudan Standard Time", "Africa/Khartoum"),
    ("South Africa Standard Time", "Africa/Johannesburg"),
    ("E. Africa Standard Time", "Africa/Nairobi"),
    ("E. Europe Standard Time", "Europe/Chisinau"),
    ("FLE Standard Time", "Europe/Kiev"),
    ("GTB Standard Time", "Europe/Bucharest"),
    ("Kaliningrad Standard Time", "Europe/Kaliningrad"),
    ("Turkey Standard Time", "Europe/Istanbul"),
    ("Syria Standard Time", "Asia/Damascus"),
    ("Middle East Standard Time", "Asia/Beirut"),
    ("Jordan Standard Time", "Asia/Amman"),
    ("West Bank Standard Time", "Asia/Hebron"),
    ("Israel Standard Time", "Asia/Jerusalem"),
    ("Arabic Standard Time", "Asia/Baghdad"),
    ("Arab Standard Time", "Asia/Riyadh"),
    ("Arabian Standard Time", "Asia/Dubai"),
    ("Iran Standard Time", "Asia/Tehran"),
    ("Russian Standard Time", "Europe/Moscow"),
    ("Belarus Standard Time", "Europe/Minsk"),
    ("Volgograd Standard Time", "Europe/Volgograd"),
    ("Russia Time Zone 3", "Europe/Samara"),
    ("Astrakhan Standard Time", "Europe/Astrakhan"),
    ("Azerbaijan Standard Time", "Asia/Baku"),
    ("Georgian Standard Time", "Asia/Tbilisi"),
    ("Caucasus Standard Time", "Asia/Yerevan"),
    ("Afghanistan Standard Time", "Asia/Kabul"),
    ("Pakistan Standard Time", "Asia/Karachi"),
    ("West Asia Standard Time", "Asia/Tashkent"),
    ("Ekaterinburg Standard Time", "Asia/Yekaterinburg"),
    ("India Standard Time", "Asia/Kolkata"),
    ("Sri Lanka Standard Time", "Asia/Colombo"),
    ("Nepal Standard Time", "Asia/Kathmandu"),
    ("Central Asia Standard Time", "Asia/Bishkek"),
    ("Bangladesh Standard Time", "Asia/Dhaka"),
    ("Omsk Standard Time", "Asia/Omsk"),
    ("Myanmar Standard Time", "Asia/Yangon"),
    ("SE Asia Standard Time", "Asia/Bangkok"),
    ("N. Central Asia Standard Time", "Asia/Novosibirsk"),
    ("North Asia Standard Time", "Asia/Krasnoyarsk"),
    ("China Standard Time", "Asia/Shanghai"),
    ("Singapore Standard Time", "Asia/Singapore"),
    ("Taipei Standard Time", "Asia/Taipei"),
    ("W. Australia Standard Time", "Australia/Perth"),
    ("Tokyo Standard Time", "Asia/Tokyo"),
    ("Korea Standard Time", "Asia/Seoul"),
    ("Cen. Australia Standard Time", "Australia/Adelaide"),
    ("AUS Central Standard Time", "Australia/Darwin"),
    ("E. Australia Standard Time", "Australia/Brisbane"),
    ("AUS Eastern Standard Time", "Australia/Sydney"),
    ("Tasmania Standard Time", "Australia/Hobart"),
    ("Vladivostok Standard Time", "Asia/Vladivostok"),
    ("West Pacific Standard Time", "Pacific/Port_Moresby"),
    ("New Zealand Standard Time", "Pacific/Auckland"),
    ("Azores Standard Time", "Atlantic/Azores"),
    ("Cape Verde Standard Time", "Atlantic/Cape_Verde"),
    ("Argentina Standard Time", "America/Buenos_Aires"),
    ("E. South America Standard Time", "America/Sao_Paulo"),
    ("SA Eastern Standard Time", "America/Cayenne"),
    ("Newfoundland Standard Time", "America/St_Johns"),
    ("Atlantic Standard Time", "America/Halifax"),
    ("SA Western Standard Time", "America/La_Paz"),
    ("Venezuela Standard Time", "America/Caracas"),
    ("Eastern Standard Time", "America/New_York"),
    ("US Eastern Standard Time", "America/Indianapolis"),
    ("SA Pacific Standard Time", "America/Bogota"),
    ("Central Standard Time", "America/Chicago"),
    ("Central Standard Time (Mexico)", "America/Mexico_City"),
    ("Canada Central Standard Time", "America/Regina"),
    ("Mountain Standard Time", "America/Denver"),
    ("US Mountain Standard Time", "America/Phoenix"),
    ("Pacific Standard Time", "America/Los_Angeles"),
    ("Alaskan Standard Time", "America/Anchorage"),
    ("Hawaiian Standard Time", "Pacific/Honolulu"),
];

/// The zones of the list, those of many people first.
pub(crate) fn all() -> impl Iterator<Item = Zone> {
    let first = ["Europe/Berlin", "Asia/Damascus", "America/New_York"];
    let all = first.into_iter().chain(NAMES.iter().map(|(_, iana)| *iana));
    all.filter_map(Zone::named)
}

/// The zone a calendar file calls `name`.
pub fn zone(name: &str) -> Option<Zone> {
    let name = name.trim().trim_matches('"');
    if let Some(zone) = Zone::named(name) {
        return Some(zone);
    }
    if let Some((_, iana)) = NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return Zone::named(iana);
    }
    // the last two or three words of a path
    let words: Vec<&str> = name.split('/').collect();
    [3, 2]
        .iter()
        .find_map(|n| Zone::named(&words[words.len().checked_sub(*n)?..].join("/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_leads_to_a_zone_of_the_world() {
        for (windows, iana) in NAMES {
            assert!(Zone::named(iana).is_some(), "{windows}: {iana}");
        }
        let names: std::collections::BTreeSet<_> = NAMES.iter().map(|(n, _)| n).collect();
        assert_eq!(names.len(), NAMES.len());
        for (name, wanted) in [
            ("Europe/Berlin", Some("Europe/Berlin")),
            ("\"w. europe standard time\"", Some("Europe/Berlin")),
            (
                "/mozilla.org/20050126_1/Asia/Damascus",
                Some("Asia/Damascus"),
            ),
            (
                "/x/America/Argentina/Salta",
                Some("America/Argentina/Salta"),
            ),
            ("Customized Time Zone", None),
            ("", None),
        ] {
            assert_eq!(zone(name).map(Zone::name), wanted, "{name}");
        }
    }
}
