// SPDX-License-Identifier: MIT OR Apache-2.0
//! Civil dates and wall-clock times for the pickers: no time zones and no
//! clock (the app says what "today" is). Day arithmetic follows Howard
//! Hinnant's days-from-civil algorithm (public domain), proleptic Gregorian.

extern crate alloc;
use alloc::string::String;

/// A calendar day. Fields are plain so `.lipos` can read and build it;
/// [`Date::new`] checks one, [`is_valid`](Date::is_valid) says whether a
/// built one is a real day. Orders by year, then month, then day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    /// The year, astronomical (year 0 is 1 BC).
    pub year: i32,
    /// 1 to 12.
    pub month: i32,
    /// 1 to the month's length.
    pub day: i32,
}

/// 2000-01-01.
impl Default for Date {
    fn default() -> Self {
        Self {
            year: 2000,
            month: 1,
            day: 1,
        }
    }
}

/// Whether `year` has a 29 February.
pub fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The number of days of `month` (1–12) in `year`; 0 for no such month.
pub fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

impl Date {
    /// The day, if it exists.
    pub fn new(year: i32, month: i32, day: i32) -> Option<Self> {
        let d = Self { year, month, day };
        d.is_valid().then_some(d)
    }

    /// Whether this is a real day.
    pub fn is_valid(self) -> bool {
        self.day >= 1 && self.day <= days_in_month(self.year, self.month)
    }

    /// Days since 1970-01-01 (negative before it).
    pub fn to_days(self) -> i64 {
        let (m, d) = (i64::from(self.month), i64::from(self.day));
        let y = i64::from(self.year) - i64::from(m <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The day `days` after 1970-01-01.
    pub fn from_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Self {
            year: year as i32,
            month: month as i32,
            day: day as i32,
        }
    }

    /// 0 for Monday to 6 for Sunday.
    pub fn weekday(self) -> i32 {
        // 1970-01-01 was a Thursday.
        (self.to_days() + 3).rem_euclid(7) as i32
    }

    /// The day `n` days later (earlier for a negative `n`).
    pub fn add_days(self, n: i64) -> Self {
        Self::from_days(self.to_days() + n)
    }

    /// The same day `n` months later, pulled back to the month's last day
    /// when it has fewer (31 January + 1 month = 28 or 29 February).
    pub fn add_months(self, n: i32) -> Self {
        let index = self.year * 12 + (self.month - 1) + n;
        let (year, month) = (index.div_euclid(12), index.rem_euclid(12) + 1);
        let day = self.day.min(days_in_month(year, month));
        Self { year, month, day }
    }

    /// The first day of this day's month.
    pub fn first_of_month(self) -> Self {
        Self { day: 1, ..self }
    }

    /// `2024-02-29` (ISO 8601).
    pub fn iso(self) -> String {
        alloc::format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// A time of day, to the minute.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    /// 0 to 23.
    pub hour: i32,
    /// 0 to 59.
    pub minute: i32,
}

impl Time {
    /// The time, if it exists.
    pub fn new(hour: i32, minute: i32) -> Option<Self> {
        ((0..24).contains(&hour) && (0..60).contains(&minute)).then_some(Self { hour, minute })
    }

    /// `n` minutes later, around the clock.
    pub fn add_minutes(self, n: i32) -> Self {
        let m = (self.hour * 60 + self.minute + n).rem_euclid(24 * 60);
        Self {
            hour: m / 60,
            minute: m % 60,
        }
    }
}

/// The words a date picker shows; Lipos has no locale, so the app picks or
/// writes them.
#[derive(Clone, Debug, PartialEq)]
pub struct DateLabels {
    /// January first.
    pub months: [String; 12],
    /// Short weekday names, Monday first.
    pub weekdays: [String; 7],
    /// The column the week starts on: 0 for Monday, 6 for Sunday.
    pub first_weekday: i32,
    /// Show dates day first (`29/02/2024`) rather than ISO (`2024-02-29`).
    pub day_first: bool,
}

impl DateLabels {
    /// English names, weeks from Monday, ISO dates.
    pub fn english() -> Self {
        Self {
            months: [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ]
            .map(String::from),
            weekdays: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].map(String::from),
            first_weekday: 0,
            day_first: false,
        }
    }

    /// Vietnamese names ("Tháng 1", "T2" … "CN"), weeks from Monday,
    /// dates day first.
    pub fn vietnamese() -> Self {
        Self {
            months: core::array::from_fn(|i| alloc::format!("Tháng {}", i + 1)),
            weekdays: ["T2", "T3", "T4", "T5", "T6", "T7", "CN"].map(String::from),
            first_weekday: 0,
            day_first: true,
        }
    }

    /// `date` as these labels write it.
    pub fn format(&self, date: Date) -> String {
        if self.day_first {
            alloc::format!("{:02}/{:02}/{:04}", date.day, date.month, date.year)
        } else {
            date.iso()
        }
    }
}

impl Default for DateLabels {
    fn default() -> Self {
        Self::english()
    }
}

#[cfg(test)]
#[path = "date_tests.rs"]
mod tests;
