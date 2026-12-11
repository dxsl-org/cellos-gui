// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;

fn d(year: i32, month: i32, day: i32) -> Date {
    Date { year, month, day }
}

#[test]
fn leap_years_and_month_ends() {
    assert!(!is_leap(1900) && is_leap(2000) && is_leap(2024) && !is_leap(2023));
    assert!(Date::new(2024, 2, 29).is_some());
    assert!(Date::new(2023, 2, 29).is_none());
    assert!(Date::new(2023, 4, 31).is_none() && Date::new(2023, 13, 1).is_none());
    assert!(Date::new(2023, 0, 1).is_none() && Date::new(2023, 1, 0).is_none());
}

#[test]
fn weekdays_of_known_days() {
    assert_eq!(d(1970, 1, 1).weekday(), 3, "Thursday");
    assert_eq!(d(2000, 1, 1).weekday(), 5, "Saturday");
    assert_eq!(d(2024, 2, 29).weekday(), 3, "Thursday");
    assert_eq!(d(1945, 9, 2).weekday(), 6, "Sunday");
}

#[test]
fn adding_months_keeps_the_day_or_takes_the_month_end() {
    assert_eq!(d(2024, 1, 31).add_months(1), d(2024, 2, 29));
    assert_eq!(d(2023, 1, 31).add_months(1), d(2023, 2, 28));
    assert_eq!(d(2024, 12, 15).add_months(1), d(2025, 1, 15));
    assert_eq!(d(2024, 1, 15).add_months(-1), d(2023, 12, 15));
    assert_eq!(d(2024, 3, 31).add_months(-13), d(2023, 2, 28));
}

#[test]
fn every_day_from_1900_to_2100_round_trips_in_order() {
    let mut day = d(1900, 1, 1);
    let mut n = day.to_days();
    while day.year <= 2100 {
        assert!(day.is_valid(), "{day:?}");
        assert_eq!(Date::from_days(n), day);
        let next = day.add_days(1);
        assert!(next > day);
        assert_eq!(next.weekday(), (day.weekday() + 1) % 7);
        day = next;
        n += 1;
    }
}

#[test]
fn times_wrap_around_the_clock() {
    assert_eq!(Time::new(24, 0), None);
    assert_eq!(
        Time::new(23, 59).unwrap().add_minutes(2),
        Time { hour: 0, minute: 1 }
    );
    assert_eq!(
        Time::default().add_minutes(-1),
        Time {
            hour: 23,
            minute: 59
        }
    );
}

#[test]
fn labels_write_dates_their_way() {
    assert_eq!(DateLabels::english().format(d(2024, 2, 9)), "2024-02-09");
    assert_eq!(DateLabels::vietnamese().format(d(2024, 2, 9)), "09/02/2024");
    assert_eq!(DateLabels::vietnamese().months[11], "Tháng 12");
}
