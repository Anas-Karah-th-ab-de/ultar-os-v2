//! `TODAY()` and `NOW()` count in the person's zone. One test alone in its process, because
//! the offset holds for the whole program.
#![allow(clippy::unwrap_used)]

use ultar_office::sheet::{excel_now, set_zone_offset};

#[test]
fn now_is_the_hour_of_the_person() {
    let utc = excel_now();
    set_zone_offset(3 * 3600);
    let hours = (excel_now() - utc) * 24.0;
    assert!((hours - 3.0).abs() < 0.05, "{hours}");
}
