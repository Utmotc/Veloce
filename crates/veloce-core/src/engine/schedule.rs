use crate::types::SpeedSchedule;
use chrono::{DateTime, Datelike, Local, Timelike};

/// Evaluate the currently active speed schedule for a given local timestamp.
/// Handles normal ranges (`start <= end`) and overnight wrap ranges (`start > end`).
/// When multiple schedules overlap, the strictest (lowest non-zero or zero) `download_bps` wins.
pub fn evaluate_active_schedule(
    schedules: &[SpeedSchedule],
    now: DateTime<Local>,
) -> Option<&SpeedSchedule> {
    let today_bit = 1u8 << now.weekday().num_days_from_monday();
    let prev_day_idx = (now.weekday().num_days_from_monday() + 6) % 7;
    let prev_bit = 1u8 << prev_day_idx;
    let cur_min = (now.hour() * 60 + now.minute()) as u16;

    schedules
        .iter()
        .filter(|s| s.enabled && is_schedule_active(s, today_bit, prev_bit, cur_min))
        .min_by_key(|s| {
            if s.download_bps == 0 {
                u64::MAX
            } else {
                s.download_bps
            }
        })
}

fn is_schedule_active(s: &SpeedSchedule, today_bit: u8, prev_bit: u8, cur_min: u16) -> bool {
    if s.days_mask == 0 {
        return false;
    }
    if s.start_minute == s.end_minute {
        // Full 24-hour window on selected days
        return (s.days_mask & today_bit) != 0;
    }
    if s.start_minute < s.end_minute {
        // Standard same-day window: [start, end)
        (s.days_mask & today_bit) != 0 && cur_min >= s.start_minute && cur_min < s.end_minute
    } else {
        // Overnight wrap window: [start, 24:00) on start day, [00:00, end) on following day
        let in_late_today = (s.days_mask & today_bit) != 0 && cur_min >= s.start_minute;
        let in_early_next = (s.days_mask & prev_bit) != 0 && cur_min < s.end_minute;
        in_late_today || in_early_next
    }
}
