use jiff::civil::{Date, Time, Weekday};
use jiff::Span;

use crate::day;
use crate::item::{Clock, Repeat, Unit};

/// What a phrase turned into. `dropped` names the part of the phrase midjournal
/// understood but has nowhere to keep, so a caller can say so rather than
/// letting it disappear quietly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub date: Date,
    pub clock: Option<Clock>,
    pub repeat: Option<Repeat>,
    pub deadline: Option<(Date, Option<Clock>)>,
    /// A time zone, which an item has nowhere to keep. Named rather than
    /// silently thrown away.
    pub dropped: Option<String>,
    /// The phrase named a day outright, so there is nothing to check. Anything
    /// counted, named by weekday, or repeating is worth showing back first.
    pub certain: bool,
}

impl Read {
    /// The markers as they go on the item line.
    pub fn marker(&self) -> String {
        let mut out = format!(">{}", day::iso(self.date));
        if let Some(clock) = self.clock {
            out.push_str(&format!(" {clock}"));
        }
        if let Some(repeat) = self.repeat {
            out.push_str(&format!(" +{}", short(repeat)));
        }
        if let Some((date, clock)) = self.deadline {
            out.push_str(&format!(" !{}", day::iso(date)));
            if let Some(clock) = clock {
                out.push_str(&format!(" {clock}"));
            }
        }
        out
    }

    /// The answer in words, for showing back to whoever typed the phrase.
    pub fn describe(&self) -> String {
        let mut out = match self.repeat {
            Some(repeat) => format!("{}, from {}", cadence(repeat), long(self.date)),
            None => long(self.date),
        };
        if let Some(clock) = self.clock {
            out.push_str(&format!(" at {clock}"));
        }
        if let Some((date, clock)) = self.deadline {
            out.push_str(&format!(", due {}", long(date)));
            if let Some(clock) = clock {
                out.push_str(&format!(" at {clock}"));
            }
        }
        out
    }
}

fn long(date: Date) -> String {
    let month = match date.month() {
        1 => "january",
        2 => "february",
        3 => "march",
        4 => "april",
        5 => "may",
        6 => "june",
        7 => "july",
        8 => "august",
        9 => "september",
        10 => "october",
        11 => "november",
        _ => "december",
    };
    format!("{} {} {month}", day::weekday(date), date.day())
}

fn cadence(repeat: Repeat) -> String {
    let one = |word: &str| word.to_string();
    match (repeat.count, repeat.unit) {
        (1, Unit::Day) => one("daily"),
        (1, Unit::Week) => one("weekly"),
        (2, Unit::Week) => one("fortnightly"),
        (1, Unit::Month) => one("monthly"),
        (1, Unit::Year) => one("yearly"),
        (count, unit) => {
            let plural = match unit {
                Unit::Day => "days",
                Unit::Week => "weeks",
                Unit::Month => "months",
                Unit::Year => "years",
            };
            format!("every {count} {plural}")
        }
    }
}

fn short(repeat: Repeat) -> String {
    let unit = match repeat.unit {
        Unit::Day => 'd',
        Unit::Week => 'w',
        Unit::Month => 'm',
        Unit::Year => 'y',
    };
    format!("{}{unit}", repeat.count)
}

/// A phrase such as `next monday`, `every 2 weeks`, or `from friday monthly`,
/// read against the day it was written on. Where no start is given the answer
/// is `on`, except that a repeat naming a weekday starts on that weekday.
pub fn read(phrase: &str, on: Date) -> Result<Read, String> {
    let lower = phrase.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    if words.is_empty() {
        return Err("say when, such as `next monday` or `every 2 weeks`".to_string());
    }

    // A deadline clause comes off first, because `due friday at 5pm` holds its
    // own day and its own time and neither belongs to the scheduled half.
    let said_due = words
        .iter()
        .position(|word| matches!(*word, "due" | "deadline"));
    let (words, due_words) = match said_due {
        Some(at) => (words[..at].to_vec(), words[at + 1..].to_vec()),
        None => (words, Vec::new()),
    };

    let (words, dropped) = without_zone(words);
    let (words, clock) = without_clock(words)?;
    let (start_words, repeat_words) = split(&words);

    let repeat = repeat(&repeat_words)?;
    let date = match start_words.is_empty() {
        true => match repeat_weekday(&repeat_words) {
            Some(weekday) => coming(on, weekday, false),
            None => on,
        },
        false => start(&start_words, on)?,
    };

    let deadline = match said_due {
        None => None,
        Some(_) => {
            let (due_words, _) = without_zone(due_words);
            let (due_words, due_clock) = without_clock(due_words)?;
            if due_words.is_empty() {
                return Err("`due` what? try `due friday` or `due 2026-10-05`".to_string());
            }
            Some((start(&due_words, on)?, due_clock))
        }
    };

    let certain = repeat.is_none()
        && dropped.is_none()
        && clock.is_none()
        && deadline.is_none()
        && named_outright(&start_words);
    Ok(Read {
        date,
        clock,
        repeat,
        deadline,
        dropped,
        certain,
    })
}

/// Whether the phrase said which day without any arithmetic. `2026-10-01` and
/// `tomorrow` leave nothing to misread; `next friday` and `in 2 weeks` do.
fn named_outright(words: &[&str]) -> bool {
    let joined = words.join(" ");
    day::written(&joined).is_some() || matches!(joined.as_str(), "today" | "tomorrow" | "yesterday")
}

/// A named zone. An item keeps a wall clock time and no zone, so `cest` is
/// reported rather than pretended about.
fn without_zone(words: Vec<&str>) -> (Vec<&str>, Option<String>) {
    let zones = [
        "utc", "gmt", "cet", "cest", "bst", "est", "edt", "pst", "pdt", "ist", "jst",
    ];
    let (zone, kept): (Vec<&str>, Vec<&str>) =
        words.into_iter().partition(|word| zones.contains(word));
    (kept, (!zone.is_empty()).then(|| zone.join(" ")))
}

/// The time of day, dropping the `at` that may introduce it.
fn without_clock(words: Vec<&str>) -> Result<(Vec<&str>, Option<Clock>), String> {
    let mut kept = Vec::new();
    let mut found = None;
    let mut index = 0;

    while index < words.len() {
        let word = words[index];
        if word == "at" {
            let Some(next) = words.get(index + 1).and_then(|next| clock_word(next)) else {
                return Err(format!(
                    "`at` what? try `at 15:00` or `at 3pm`, not `at {}`",
                    words.get(index + 1).unwrap_or(&"")
                ));
            };
            found = Some(next);
            index += 2;
            continue;
        }
        match clock_word(word) {
            Some(clock) => found = Some(clock),
            None => kept.push(word),
        }
        index += 1;
    }

    Ok((kept, found))
}

/// `15:00`, `3pm`, `3:30pm`, and any of those joined by `-` into a range.
fn clock_word(word: &str) -> Option<Clock> {
    match word.split_once('-') {
        Some((from, to)) => Some(Clock {
            from: one_time(from)?,
            to: Some(one_time(to)?),
        }),
        None => Some(Clock {
            from: one_time(word)?,
            to: None,
        }),
    }
}

fn one_time(word: &str) -> Option<Time> {
    let (body, shift) = match (word.strip_suffix("am"), word.strip_suffix("pm")) {
        (Some(body), _) => (body, Some(false)),
        (_, Some(body)) => (body, Some(true)),
        _ => (word, None),
    };

    let (hour, minute) = match body.split_once(':') {
        Some((hour, minute)) => (hour, minute.parse::<i8>().ok()?),
        // A bare number is only a time when it said am or pm. `in 3 days` is
        // not three o'clock.
        None => (body, if shift.is_some() { 0 } else { return None }),
    };

    let mut hour: i8 = hour.parse().ok()?;
    match shift {
        Some(true) if hour < 12 => hour += 12,
        Some(false) if hour == 12 => hour = 0,
        _ => {}
    }

    (hour < 24 && minute < 60)
        .then(|| Time::new(hour, minute, 0, 0).ok())
        .flatten()
}

/// The start half and the repeat half. `from x every y` says which is which,
/// and otherwise the repeat is whatever runs from the first repeating word.
fn split<'a>(words: &[&'a str]) -> (Vec<&'a str>, Vec<&'a str>) {
    if let Some(at) = words.iter().position(|word| *word == "from") {
        let after = &words[at + 1..];
        let until = after
            .iter()
            .position(|word| repeating(word))
            .unwrap_or(after.len());
        return (after[..until].to_vec(), after[until..].to_vec());
    }

    match words.iter().position(|word| repeating(word)) {
        Some(at) => (words[..at].to_vec(), words[at..].to_vec()),
        None => (words.to_vec(), Vec::new()),
    }
}

fn repeating(word: &str) -> bool {
    matches!(
        word,
        "every" | "daily" | "weekly" | "fortnightly" | "monthly" | "yearly" | "annually"
    )
}

fn repeat(words: &[&str]) -> Result<Option<Repeat>, String> {
    let Some((first, rest)) = words.split_first() else {
        return Ok(None);
    };

    let plain = |count: i64, unit: Unit| Ok(Some(Repeat { count, unit }));
    match *first {
        "daily" => return plain(1, Unit::Day),
        "weekly" => return plain(1, Unit::Week),
        "fortnightly" => return plain(2, Unit::Week),
        "monthly" => return plain(1, Unit::Month),
        "yearly" | "annually" => return plain(1, Unit::Year),
        "every" => {}
        other => return Err(format!("cannot read `{other}` as a repeat")),
    }

    let (count, rest) = match rest.split_first() {
        Some((word, tail)) if *word == "other" => (2, tail),
        Some((word, tail)) => match word.parse::<i64>() {
            Ok(number) if number > 0 => (number, tail),
            _ => (1, rest),
        },
        None => return Err("`every` what? try `every week` or `every 2 days`".to_string()),
    };

    let Some(unit) = rest.first() else {
        return Err("`every` what? try `every week` or `every 2 days`".to_string());
    };

    let unit = match trim_plural(unit) {
        "day" => Unit::Day,
        "week" => Unit::Week,
        "month" => Unit::Month,
        "year" => Unit::Year,
        other => match weekday(other) {
            // `every monday` is a weekly repeat whose start the caller picks.
            Some(_) => Unit::Week,
            None => return Err(format!("cannot read `{other}` as something to repeat by")),
        },
    };

    Ok(Some(Repeat { count, unit }))
}

fn repeat_weekday(words: &[&str]) -> Option<Weekday> {
    words.iter().find_map(|word| weekday(trim_plural(word)))
}

fn trim_plural(word: &str) -> &str {
    word.strip_suffix('s').unwrap_or(word)
}

fn start(words: &[&str], on: Date) -> Result<Date, String> {
    let joined = words.join(" ");

    if let Some(date) = day::written(&joined) {
        return Ok(date);
    }

    match joined.as_str() {
        "today" | "now" => return Ok(on),
        "tomorrow" => return shift(on, Span::new().days(1)),
        "yesterday" => return shift(on, Span::new().days(-1)),
        _ => {}
    }

    if let Some(rest) = joined.strip_prefix("next ") {
        if let Some(weekday) = weekday(rest) {
            return Ok(coming(on, weekday, true));
        }
        return match trim_plural(rest) {
            "week" => shift(on, Span::new().weeks(1)),
            "month" => shift(on, Span::new().months(1)),
            "year" => shift(on, Span::new().years(1)),
            "day" => shift(on, Span::new().days(1)),
            other => Err(format!("cannot read `next {other}`")),
        };
    }

    if let Some(rest) = joined.strip_prefix("in ") {
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if let [count, unit] = parts.as_slice() {
            let count: i64 = count
                .parse()
                .map_err(|_| format!("cannot read `{count}` as a number of {unit}"))?;
            return match trim_plural(unit) {
                "day" => shift(on, Span::new().days(count)),
                "week" => shift(on, Span::new().weeks(count)),
                "month" => shift(on, Span::new().months(count)),
                "year" => shift(on, Span::new().years(count)),
                other => Err(format!("cannot read `{other}` as a length of time")),
            };
        }
    }

    if let Some(weekday) = weekday(&joined) {
        return Ok(coming(on, weekday, false));
    }

    Err(format!(
        "cannot read `{joined}` as a day. Try `tomorrow`, `next monday`, \
         `in 2 weeks`, or a date such as 2026-10-01"
    ))
}

/// The next `weekday`. `strictly` is what separates `next monday`, which is
/// always a different day, from `monday`, which is today when today is one.
fn coming(on: Date, weekday: Weekday, strictly: bool) -> Date {
    let mut date = on;
    if strictly {
        date = date.tomorrow().unwrap_or(date);
    }
    while date.weekday() != weekday {
        match date.tomorrow() {
            Ok(next) => date = next,
            Err(_) => return date,
        }
    }
    date
}

fn shift(on: Date, span: Span) -> Result<Date, String> {
    on.checked_add(span)
        .map_err(|error| format!("cannot move from {on}: {error}"))
}

fn weekday(word: &str) -> Option<Weekday> {
    Some(match word {
        "monday" | "mon" => Weekday::Monday,
        "tuesday" | "tue" | "tues" => Weekday::Tuesday,
        "wednesday" | "wed" => Weekday::Wednesday,
        "thursday" | "thu" | "thur" | "thurs" => Weekday::Thursday,
        "friday" | "fri" => Weekday::Friday,
        "saturday" | "sat" => Weekday::Saturday,
        "sunday" | "sun" => Weekday::Sunday,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A monday, so `next monday` and `monday` differ visibly.
    fn on() -> Date {
        Date::new(2026, 9, 14).unwrap()
    }

    fn marker(phrase: &str) -> String {
        read(phrase, on()).unwrap().marker()
    }

    #[test]
    fn a_day_on_its_own() {
        assert_eq!(marker("today"), ">2026-09-14");
        assert_eq!(marker("tomorrow"), ">2026-09-15");
        assert_eq!(marker("2026-10-01"), ">2026-10-01");
        assert_eq!(marker("2026/10/01"), ">2026-10-01");
    }

    #[test]
    fn next_weekday_always_moves_and_a_bare_one_may_not() {
        // The 14th is a monday.
        assert_eq!(marker("monday"), ">2026-09-14");
        assert_eq!(marker("next monday"), ">2026-09-21");
        assert_eq!(marker("friday"), ">2026-09-18");
        assert_eq!(marker("next friday"), ">2026-09-18");
        assert_eq!(marker("fri"), ">2026-09-18");
    }

    #[test]
    fn a_length_of_time_from_today() {
        assert_eq!(marker("in 3 days"), ">2026-09-17");
        assert_eq!(marker("in 2 weeks"), ">2026-09-28");
        assert_eq!(marker("next week"), ">2026-09-21");
        assert_eq!(marker("next month"), ">2026-10-14");
    }

    #[test]
    fn a_repeat_with_no_start_begins_today() {
        assert_eq!(marker("daily"), ">2026-09-14 +1d");
        assert_eq!(marker("every day"), ">2026-09-14 +1d");
        assert_eq!(marker("weekly"), ">2026-09-14 +1w");
        assert_eq!(marker("monthly"), ">2026-09-14 +1m");
        assert_eq!(marker("every 2 weeks"), ">2026-09-14 +2w");
        assert_eq!(marker("every other week"), ">2026-09-14 +2w");
    }

    #[test]
    fn a_repeat_naming_a_weekday_starts_on_it() {
        assert_eq!(marker("every monday"), ">2026-09-14 +1w");
        assert_eq!(marker("every friday"), ">2026-09-18 +1w");
    }

    #[test]
    fn from_says_where_the_repeat_begins() {
        assert_eq!(marker("from friday every month"), ">2026-09-18 +1m");
        assert_eq!(marker("from friday monthly"), ">2026-09-18 +1m");
        assert_eq!(marker("from tomorrow daily"), ">2026-09-15 +1d");
        assert_eq!(marker("from 2026-12-01 every 3 months"), ">2026-12-01 +3m");
    }

    #[test]
    fn a_time_of_day_is_kept_and_only_the_zone_is_not() {
        let found = read("from friday monthly at 3pm cest", on()).unwrap();
        assert_eq!(found.marker(), ">2026-09-18 15:00 +1m");
        assert_eq!(found.dropped, Some("cest".to_string()));

        assert_eq!(marker("tomorrow at 15:30"), ">2026-09-15 15:30");
        assert_eq!(marker("tomorrow 9am-5pm"), ">2026-09-15 09:00-17:00");
        assert_eq!(marker("friday at 09:30"), ">2026-09-18 09:30");
        assert_eq!(read("tomorrow", on()).unwrap().dropped, None);
    }

    #[test]
    fn midday_and_midnight_are_the_two_that_catch_people_out() {
        assert_eq!(marker("tomorrow at 12pm"), ">2026-09-15 12:00");
        assert_eq!(marker("tomorrow at 12am"), ">2026-09-15 00:00");
    }

    #[test]
    fn due_names_a_deadline_of_its_own() {
        assert_eq!(marker("due friday"), ">2026-09-14 !2026-09-18");
        assert_eq!(
            marker("tomorrow due next monday"),
            ">2026-09-15 !2026-09-21"
        );
        assert_eq!(
            marker("from friday monthly due 2026-10-05 at 17:00"),
            ">2026-09-18 +1m !2026-10-05 17:00"
        );

        let found = read("tomorrow at 9am due friday at 5pm", on()).unwrap();
        assert_eq!(found.marker(), ">2026-09-15 09:00 !2026-09-18 17:00");
        assert_eq!(
            found.describe(),
            "tuesday 15 september at 09:00, due friday 18 september at 17:00"
        );
    }

    #[test]
    fn a_number_that_is_not_a_time_stays_a_number() {
        assert_eq!(marker("in 3 days"), ">2026-09-17");
        assert_eq!(marker("every 2 weeks"), ">2026-09-14 +2w");
        assert!(read("tomorrow at lunchtime", on())
            .unwrap_err()
            .contains("at 3pm"));
        assert!(read("due", on()).unwrap_err().contains("due friday"));
    }

    #[test]
    fn a_day_named_outright_needs_no_checking_and_the_rest_does() {
        for phrase in ["today", "tomorrow", "2026-10-01", "20261001"] {
            assert!(read(phrase, on()).unwrap().certain, "{phrase}");
        }
        for phrase in [
            "next monday",
            "friday",
            "in 2 weeks",
            "daily",
            "from friday monthly",
            "tomorrow at 3pm",
        ] {
            assert!(!read(phrase, on()).unwrap().certain, "{phrase}");
        }
    }

    #[test]
    fn the_answer_reads_back_in_words() {
        assert_eq!(
            read("next monday", on()).unwrap().describe(),
            "monday 21 september"
        );
        assert_eq!(
            read("from friday every 2 weeks", on()).unwrap().describe(),
            "fortnightly, from friday 18 september"
        );
        assert_eq!(
            read("every 3 months", on()).unwrap().describe(),
            "every 3 months, from monday 14 september"
        );
        assert_eq!(
            read("daily", on()).unwrap().describe(),
            "daily, from monday 14 september"
        );
    }

    #[test]
    fn nonsense_says_what_it_would_have_taken() {
        let error = read("sometime soonish", on()).unwrap_err();
        assert!(error.contains("next monday"), "{error}");

        assert!(read("every", on()).unwrap_err().contains("every week"));
        assert!(read("every banana", on()).unwrap_err().contains("banana"));
        assert!(read("", on()).unwrap_err().contains("next monday"));
    }
}
