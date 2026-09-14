use jiff::civil::Date;

use crate::config::Config;
use crate::day;
use crate::item::{self, Item, State, Todo};

pub struct Entry {
    pub state: State,
    pub priority: Option<char>,
    pub title: String,
    pub tags: Vec<String>,
    pub category: String,
    pub scheduled: Option<Date>,
    pub due: Option<Date>,
    pub repeat: Option<String>,
    /// The first day this title appeared in an unbroken run up to the day being
    /// read. One task carried for a week is one entry, seven days old.
    pub since: Date,
}

/// How many days before a deadline it starts showing, which is org's default.
const WARNING_DAYS: i32 = 14;

impl Entry {
    pub fn age(&self, on: Date) -> i32 {
        on.since(self.since).map_or(0, |span| span.get_days())
    }

    /// Days until the deadline, or a number past any warning when there is none.
    fn warning(&self, on: Date) -> i32 {
        self.due.map_or(i32::MAX, |date| {
            date.since(on).map_or(0, |span| span.get_days())
        })
    }
}

/// Every open item in the note for `on`, oldest first within its priority,
/// with the items that are not due yet held back.
pub fn read(config: &Config, on: Date, tag: Option<&str>) -> Result<Vec<Entry>, String> {
    let path = config.note_path(on);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "no note for {}. `midjournal {} --path` creates one",
                day::iso(on),
                day::iso(on)
            ))
        }
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };

    let mut entries = Vec::new();
    for group in item::read(&text, &config.todo) {
        let category = group
            .heading
            .as_ref()
            .map_or_else(String::new, |heading| heading.name.clone());
        for found in group.items {
            open(&found, &category, &mut entries);
        }
    }

    if let Some(wanted) = tag {
        entries.retain(|entry| entry.tags.iter().any(|tag| tag == wanted));
    }
    age(config, on, &mut entries)?;

    // By keyword first, in the order the sequence names them, so `WAITING`
    // lands below `TODO` because that is where it was written. Then by
    // priority, highest first. Then oldest first.
    entries.sort_by(|left, right| {
        left.state
            .rank
            .cmp(&right.state.rank)
            .then(rank(right.priority).cmp(&rank(left.priority)))
            .then(left.since.cmp(&right.since))
    });

    Ok(entries)
}

/// Where a priority sorts, doubled so that an item carrying none can sit
/// between two that do. No priority means ordinary rather than lowest, which is
/// how org reads an unset one: `[2]` is a thing you have said is below normal,
/// and an unmarked item has not been said anything about.
fn rank(priority: Option<char>) -> u32 {
    match priority.and_then(|digit| digit.to_digit(10)) {
        Some(digit) => digit * 2,
        None => 5,
    }
}

fn open(found: &Item, category: &str, entries: &mut Vec<Entry>) {
    if !found.state.closed {
        entries.push(Entry {
            state: found.state.clone(),
            priority: found.priority,
            title: found.title.clone(),
            tags: found.tags.clone(),
            category: category.to_string(),
            scheduled: found.scheduled.as_ref().map(|scheduled| scheduled.date),
            due: found.deadline.as_ref().map(|deadline| deadline.date),
            repeat: found
                .scheduled
                .as_ref()
                .and_then(|scheduled| scheduled.repeat)
                .map(|repeat| repeat.to_string()),
            since: Date::MAX,
        });
    }

    for child in &found.children {
        open(child, category, entries);
    }
}

/// How far back each title runs without a gap. The walk stops at the first
/// earlier note that is missing a title, because carry is what makes the run
/// unbroken and a gap means the item was written again rather than carried.
fn age(config: &Config, on: Date, entries: &mut [Entry]) -> Result<(), String> {
    for entry in entries.iter_mut() {
        entry.since = on;
    }

    let mut tracking: Vec<usize> = (0..entries.len()).collect();
    for date in day::dates_descending(config) {
        if tracking.is_empty() {
            break;
        }
        if date >= on {
            continue;
        }

        let path = config.note_path(date);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let titles = titles(&text, &config.todo);

        tracking.retain(|index| {
            if !titles.contains(&entries[*index].title) {
                return false;
            }
            entries[*index].since = date;
            true
        });
    }

    Ok(())
}

fn titles(note: &str, todo: &Todo) -> Vec<String> {
    let mut found = Vec::new();
    for group in item::read(note, todo) {
        for item in group.items {
            push_titles(&item, &mut found);
        }
    }
    found
}

fn push_titles(found: &Item, out: &mut Vec<String>) {
    out.push(found.title.clone());
    for child in &found.children {
        push_titles(child, out);
    }
}

pub fn format(entries: &[Entry], on: Date) -> String {
    let mut out = format!(
        "{}  {}, week {}\n",
        day::iso(on),
        day::weekday(on),
        day::iso_week(on)
    );

    // A deadline inside the warning period pulls an item forward even when it
    // is scheduled for later, which is the whole point of having said one.
    let (due, later): (Vec<&Entry>, Vec<&Entry>) = entries.iter().partition(|entry| {
        entry.scheduled.is_none_or(|date| date <= on) || entry.warning(on) <= WARNING_DAYS
    });

    let width = entries
        .iter()
        .map(|entry| entry.state.keyword.len())
        .max()
        .unwrap_or(0);

    if due.is_empty() {
        out.push_str("\nnothing open\n");
    } else {
        out.push('\n');
        for entry in &due {
            out.push_str(&line(entry, on, width));
        }
    }

    if !later.is_empty() {
        out.push_str("\nlater\n");
        for entry in &later {
            out.push_str(&line(entry, on, width));
        }
    }

    out
}

fn line(entry: &Entry, on: Date, width: usize) -> String {
    let mut title = entry.title.clone();
    for tag in &entry.tags {
        title.push_str(&format!(" :{tag}:"));
    }

    let mut when = match (entry.scheduled, &entry.repeat) {
        (Some(date), Some(repeat)) => format!("{}, every {repeat}", day::iso(date)),
        (Some(date), None) => day::iso(date),
        (None, _) => format!("{}d", entry.age(on)),
    };
    if let Some(date) = entry.due {
        let days = entry.warning(on);
        when.push_str(&match days {
            0 => ", due today".to_string(),
            days if days < 0 => format!(", {} days over", -days),
            days => format!(", due {} in {days}d", day::iso(date)),
        });
    }

    format!(
        "  {:<width$}  {}  {:<48}  {:<16}  {}\n",
        entry.state.keyword,
        entry.priority.unwrap_or(' '),
        title,
        entry.category,
        when
    )
}
