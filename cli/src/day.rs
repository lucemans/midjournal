use std::path::PathBuf;

use jiff::civil::{Date, Weekday};
use jiff::{Span, Zoned};

use crate::config::Config;

pub fn current(rollover_hour: i8) -> Result<Date, String> {
    let now = Zoned::now();
    let shifted = now
        .checked_sub(Span::new().hours(i64::from(rollover_hour)))
        .map_err(|error| format!("cannot apply the rollover hour: {error}"))?;
    Ok(shifted.date())
}

pub fn iso(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

pub fn weekday(date: Date) -> &'static str {
    match date.weekday() {
        Weekday::Monday => "monday",
        Weekday::Tuesday => "tuesday",
        Weekday::Wednesday => "wednesday",
        Weekday::Thursday => "thursday",
        Weekday::Friday => "friday",
        Weekday::Saturday => "saturday",
        Weekday::Sunday => "sunday",
    }
}

pub fn iso_week(date: Date) -> i8 {
    date.iso_week_date().week()
}

pub fn previous_note(config: &Config, before: Date) -> Option<PathBuf> {
    dates_descending(config)
        .into_iter()
        .filter(|date| *date < before)
        .map(|date| config.note_path(date))
        .find(|note| note.is_file())
}

fn descending_numbers(directory: &std::path::Path, width: usize) -> Vec<i32> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };

    let mut numbers: Vec<i32> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if name.len() != width || !name.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            name.parse().ok()
        })
        .collect();

    numbers.sort_unstable_by(|a, b| b.cmp(a));
    numbers
}

pub fn dates_descending(config: &Config) -> Vec<Date> {
    let mut dates = Vec::new();

    for year in descending_numbers(&config.directory, 4) {
        let year_dir = config.directory.join(format!("{year:04}"));
        for month in descending_numbers(&year_dir, 2) {
            let month_dir = year_dir.join(format!("{month:02}"));
            for day in descending_numbers(&month_dir, 2) {
                if let Ok(date) = Date::new(year as i16, month as i8, day as i8) {
                    dates.push(date);
                }
            }
        }
    }

    dates
}

pub fn of_timestamp(at: &str, rollover_hour: i8) -> Result<Date, String> {
    let moment: jiff::Timestamp = at
        .parse()
        .map_err(|error| format!("cannot read the time `{at}`: {error}"))?;

    moment
        .in_tz(&local_zone_name())
        .map_err(|error| format!("cannot put `{at}` in the local zone: {error}"))?
        .checked_sub(Span::new().hours(i64::from(rollover_hour)))
        .map(|shifted| shifted.date())
        .map_err(|error| format!("cannot apply the rollover hour: {error}"))
}

fn local_zone_name() -> String {
    Zoned::now()
        .time_zone()
        .iana_name()
        .unwrap_or("UTC")
        .to_string()
}

pub fn window(date: Date, rollover_hour: i8) -> Result<(jiff::Timestamp, jiff::Timestamp), String> {
    let zone = local_zone_name();
    let start = date
        .at(rollover_hour, 0, 0, 0)
        .in_tz(&zone)
        .map_err(|error| format!("cannot put {date} in the local zone: {error}"))?;
    let end = start
        .checked_add(Span::new().days(1))
        .map_err(|error| format!("cannot advance a day from {date}: {error}"))?;

    Ok((start.timestamp(), end.timestamp()))
}

pub fn parse(input: &str, rollover_hour: i8) -> Result<Date, String> {
    let trimmed = input.trim();

    match trimmed.to_lowercase().as_str() {
        "today" => return current(rollover_hour),
        "yesterday" => return shift(current(rollover_hour)?, -1),
        "tomorrow" => return shift(current(rollover_hour)?, 1),
        _ => {}
    }

    written(trimmed).ok_or_else(|| {
        format!(
            "cannot read the date `{input}`. Try `today`, `yesterday`, `tomorrow`, \
             or a date such as 2026-08-23"
        )
    })
}

pub fn shift(date: Date, days: i64) -> Result<Date, String> {
    date.checked_add(Span::new().days(days))
        .map_err(|error| format!("cannot move {days} days from {date}: {error}"))
}

pub fn written(value: &str) -> Option<Date> {
    let parts: Vec<&str> = value.split(['-', '/', '.']).collect();

    let (year, month, day) = match parts.as_slice() {
        [year, month, day] => (*year, *month, *day),
        [whole] if whole.len() == 8 && whole.bytes().all(|byte| byte.is_ascii_digit()) => {
            (&whole[..4], &whole[4..6], &whole[6..])
        }
        _ => return None,
    };

    Date::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_can_be_written_the_way_it_comes_to_hand() {
        let expected = Date::new(2026, 8, 23).unwrap();
        for input in [
            "2026-08-23",
            "2026/08/23",
            "20260823",
            "2026-8-23",
            "2026.08.23",
        ] {
            assert_eq!(written(input), Some(expected), "{input}");
        }
    }

    #[test]
    fn nonsense_is_not_a_date() {
        for input in ["", "tomorrowish", "2026-13-01", "2026-08", "202608231"] {
            assert_eq!(written(input), None, "{input}");
        }
    }

    #[test]
    fn a_named_day_is_relative_to_the_rollover() {
        let today = current(4).unwrap();
        assert_eq!(parse("today", 4).unwrap(), today);
        assert_eq!(parse("Yesterday", 4).unwrap(), shift(today, -1).unwrap());
        assert_eq!(parse(" tomorrow ", 4).unwrap(), shift(today, 1).unwrap());
    }

    #[test]
    fn an_unreadable_date_says_what_it_would_have_taken() {
        let error = parse("last tuesday", 4).unwrap_err();
        assert!(error.contains("today"), "{error}");
        assert!(error.contains("2026-08-23"), "{error}");
    }
}
