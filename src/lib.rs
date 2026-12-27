//! Calendar dates are local YYYYMMDD values. Instants are Unix milliseconds.
const PRE: i32 = 0;
const LIVE: i32 = 1;
const FINAL: i32 = 2;
const HOUR: i64 = 3_600_000;

pub fn is_live(state: i32) -> bool {
    state == LIVE
}

// 0 = no action, 1 = choose channel, 2 = preview, 3 = expand preview.
#[no_mangle]
pub extern "C" fn match_action(
    state: i32,
    _day: i32,
    _today: i32,
    matched: i32,
    playing: i32,
) -> i32 {
    if !is_live(state) {
        return 0;
    }
    if playing != 0 {
        3
    } else if matched != 0 {
        2
    } else {
        1
    }
}

// Lower values appear first. Negative values are excluded.
#[no_mangle]
pub extern "C" fn fixture_rank(state: i32, start: i64, now: i64, featured: i32) -> i32 {
    let delta = start.saturating_sub(now);
    match state {
        LIVE => 0,
        PRE if featured != 0 && delta >= 0 => 1,
        PRE if featured == 0 && delta > -6 * HOUR && delta < 168 * HOUR => 1,
        FINAL if featured == 0 && delta > -8 * HOUR => 2,
        _ => -1,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn day_boundary() {
        assert_eq!(match_action(PRE, 20270101, 20261231, 1, 1), 0);
        assert_eq!(match_action(PRE, 20261231, 20261231, 1, 0), 0);
        assert_eq!(match_action(LIVE, 20261231, 20270101, 1, 1), 3);
        assert_eq!(match_action(LIVE, 20261231, 20270101, 0, 0), 1);
        assert_eq!(match_action(FINAL, 20261231, 20261231, 1, 0), 0);
    }
    #[test]
    fn future_and_recent() {
        assert_eq!(fixture_rank(PRE, 720 * HOUR, 0, 1), 1);
        assert_eq!(fixture_rank(PRE, 168 * HOUR, 0, 0), -1);
        assert_eq!(fixture_rank(FINAL, 0, 8 * HOUR, 0), -1);
        assert_eq!(fixture_rank(LIVE, 0, 1, 1), 0);
    }
}
