use std::path::{Path, PathBuf};

use jiff::civil::Date;
use jiff::Span;

use crate::config::{self, Config};
use crate::day;
use crate::item::Todo;

/// How many days of history the sandbox is born with. Four is enough for carry
/// to have something to carry and for the agenda to show an age above zero.
const HISTORY: i64 = 4;

pub struct Sandbox {
    pub root: PathBuf,
    pub tutor: PathBuf,
    pub settings: Config,
}

/// Writes the sandbox where it is missing and leaves what is there alone, so
/// that running the tutor again resumes rather than discarding your edits.
pub fn lay_out(todo: &Todo, rollover_hour: i8, today: Date) -> Result<Sandbox, String> {
    let root = config::state_directory()?.join("tutor");
    let journal = root.join("journal");
    let settings_path = root.join("midjournal.conf");
    let template = root.join("template.md");
    let tutor = root.join("TUTOR.md");

    std::fs::create_dir_all(&journal)
        .map_err(|error| format!("cannot create {}: {error}", journal.display()))?;

    write(
        &settings_path,
        &format!(
            "directory = {}\nrollover_hour = {rollover_hour}\ntemplate = {}\ntodo = {}\n",
            quoted(&journal),
            quoted(&template),
            toml_string(&todo.sequence()),
        ),
    )?;
    write(&template, TEMPLATE)?;

    let words = Words::of(todo);
    write(
        &tutor,
        &text(&words, todo, today, &root, &journal, &settings_path)?,
    )?;

    let settings = Config {
        directory: journal,
        rollover_hour,
        template: Some(template),
        todo: todo.clone(),
        github_token_file: None,
        source: Some(settings_path),
    };

    for (date, note) in history(&words, today)? {
        let path = settings.note_path(date);
        if path.exists() {
            continue;
        }
        let directory = settings.day_directory(date);
        std::fs::create_dir_all(&directory)
            .map_err(|error| format!("cannot create {}: {error}", directory.display()))?;
        write(&path, &note)?;
    }

    // What `sync` would have left behind, so the links the template puts under
    // `## activity` have an icon and a title to draw rather than being bare.
    let activity = settings.activity_path(today);
    if !activity.exists() {
        let directory = settings.day_directory(today);
        std::fs::create_dir_all(&directory)
            .map_err(|error| format!("cannot create {}: {error}", directory.display()))?;
        write(
            &activity,
            &ACTIVITY.replace("{{at}}", &format!("{}T12:00:00Z", day::iso(today))),
        )?;
    }

    Ok(Sandbox {
        root,
        tutor,
        settings,
    })
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn quoted(path: &Path) -> String {
    toml_string(&config::display(path))
}

fn toml_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The five roles the tutor's examples need a keyword for. A sequence naming
/// fewer than five reuses one rather than leaving a gap, so every example stays
/// something the reader's own configuration can parse.
struct Words {
    todo: String,
    doing: String,
    waiting: String,
    done: String,
    dropped: String,
    count: usize,
    /// Where four presses of `shift+right` from the last open keyword land.
    cycle: String,
}

impl Words {
    fn of(todo: &Todo) -> Self {
        let (open, closed) = todo.split();
        let all: Vec<&String> = open.iter().chain(closed).collect();
        let from = open.len() - 1;

        Self {
            todo: open[0].clone(),
            doing: open.get(1).unwrap_or(&open[0]).clone(),
            waiting: open.last().expect("a sequence has an open keyword").clone(),
            done: closed[0].clone(),
            dropped: closed.last().expect("and a closed one").clone(),
            count: all.len(),
            cycle: (1..=4)
                .map(|step| all[(from + step) % all.len()].as_str())
                .collect::<Vec<_>>()
                .join(", "),
        }
    }
}

fn back(date: Date, days: i64) -> Result<Date, String> {
    date.checked_sub(Span::new().days(days))
        .map_err(|error| format!("cannot count back {days} days from {date}: {error}"))
}

fn ahead(date: Date, days: i64) -> Result<Date, String> {
    date.checked_add(Span::new().days(days))
        .map_err(|error| format!("cannot count on {days} days from {date}: {error}"))
}

fn months_on(date: Date, months: i64) -> Result<Date, String> {
    date.checked_add(Span::new().months(months))
        .map_err(|error| format!("cannot count on {months} months from {date}: {error}"))
}

fn month_start(date: Date) -> Result<Date, String> {
    Date::new(date.year(), date.month(), 1).map_err(|error| error.to_string())
}

fn path_of(date: Date) -> String {
    format!("{:04}/{:02}/{:02}", date.year(), date.month(), date.day())
}

fn head(date: Date) -> String {
    format!(
        "---\ndate: {}\n---\n\n# {}, week {}\n",
        day::iso(date),
        day::weekday(date),
        day::iso_week(date)
    )
}

/// The days behind today, oldest first. The same two items run through all of
/// them so the agenda can say how long they have been carried, and the most
/// recent one holds one example of every marker there is.
fn history(words: &Words, today: Date) -> Result<Vec<(Date, String)>, String> {
    let Words {
        todo,
        doing,
        waiting,
        done,
        dropped,
        ..
    } = words;
    let rent = day::iso(month_start(today)?);

    let mut days = Vec::new();
    for count_back in (1..=HISTORY).rev() {
        let date = back(today, count_back)?;
        let mut note = head(date);
        note.push_str(&format!(
            "\n## open-lavatory :work:\n\n\
             - {todo} [5] write the retry test\n\
             - {todo} chase the flaky signalling test\n"
        ));
        if count_back < HISTORY {
            note.push_str(&format!(
                "\n## errands :home:\n\n- {todo} pay rent >{rent} +1m\n"
            ));
        }
        days.push((date, note));
    }

    let yesterday = back(today, 1)?;
    let full = format!(
        "{}\n\
         ## open-lavatory :work:\n\n\
         - {todo} [5] write the retry test\n\
         \x20 - blocked on [open-lavatory#141](https://github.com/open-lavatory/open-lavatory/pull/141)\n\
         - {waiting} chase the flaky signalling test\n\
         - {done} land the transport swap\n\
         \x20 - {todo} update the changelog\n\
         - {dropped} rewrite the discovery loop\n\n\
         ## nixos :home:\n\n\
         - {doing} [3] pin the kernel\n\
         - {todo} renew the tls certificate >{soon}\n\
         - rebuilt twice, both fine\n\n\
         ### boot :urgent:\n\n\
         - {todo} shrink the initrd\n\n\
         ## errands :home:\n\n\
         - {done} pay rent >{rent} +1m\n\
         - [x] read for an hour >{yesterday} +1d\n\
         - [ ] book the boiler service\n",
        head(yesterday),
        soon = day::iso(ahead(today, 6)?),
        yesterday = day::iso(yesterday),
    );

    let last = days.len() - 1;
    days[last].1 = full;
    Ok(days)
}

const TEMPLATE: &str = "\
---
date: {{date}}
---

# {{weekday}}, week {{week}}

{{carry}}

## activity

- [open-lavatory#141](https://github.com/open-lavatory/open-lavatory/pull/141)
- [open-lavatory@891501c](https://github.com/open-lavatory/open-lavatory/commit/891501c)
- [dotfiles#12](https://github.com/lucemans/dotfiles/pull/12)
";

const ACTIVITY: &str = concat!(
    r#"{"id":"gh:open-lavatory/open-lavatory#141","kind":"pr","at":"{{at}}","#,
    r#""title":"Retry on 502 from the signalling peer","events":["reviewed"]}"#,
    "\n",
    r#"{"id":"gh:open-lavatory/open-lavatory@891501c","kind":"commit","at":"{{at}}","#,
    r#""title":"Pin the runner image"}"#,
    "\n",
    r#"{"id":"gh:lucemans/dotfiles#12","kind":"pr","at":"{{at}}","#,
    r#""title":"Bump the flake inputs"}"#,
    "\n",
);

/// The tutor, filled in with the reader's own keywords, their own sandbox paths
/// and the days around today, so that nothing in it has to be translated before
/// it can be typed.
fn text(
    words: &Words,
    todo: &Todo,
    today: Date,
    root: &Path,
    journal: &Path,
    settings: &Path,
) -> Result<String, String> {
    let yesterday = back(today, 1)?;
    let tomorrow = ahead(today, 1)?;
    let rent = month_start(today)?;
    let (open, closed) = todo.split();

    Ok(BODY
        .replace("{{todo}}", &words.todo)
        .replace("{{doing}}", &words.doing)
        .replace("{{waiting}}", &words.waiting)
        .replace("{{done}}", &words.done)
        .replace("{{dropped}}", &words.dropped)
        .replace("{{count}}", &words.count.to_string())
        .replace("{{cycle}}", &words.cycle)
        .replace("{{sequence}}", &todo.sequence())
        .replace(
            "{{sequence_with_maybe}}",
            &format!("{} MAYBE | {}", open.join(" "), closed.join(" ")),
        )
        .replace("{{states}}", &box_of(todo))
        .replace("{{root}}", &config::display(root))
        .replace("{{journal}}", &config::display(journal))
        .replace("{{config}}", &config::display(settings))
        .replace("{{today}}", &day::iso(today))
        .replace("{{yesterday}}", &day::iso(yesterday))
        .replace("{{tomorrow}}", &day::iso(tomorrow))
        .replace("{{oldest}}", &day::iso(back(today, HISTORY)?))
        .replace("{{soon}}", &day::iso(ahead(today, 6)?))
        .replace("{{rent_last}}", &day::iso(rent))
        .replace("{{rent}}", &day::iso(months_on(rent, 1)?))
        .replace("{{rent_after}}", &day::iso(months_on(rent, 2)?))
        .replace("{{today_path}}", &path_of(today))
        .replace("{{yesterday_path}}", &path_of(yesterday))
        .replace("{{tomorrow_path}}", &path_of(tomorrow)))
}

/// The picker as the reader will see it, drawn around their own keywords rather
/// than around the ones this was written with.
fn box_of(todo: &Todo) -> String {
    const PROMPT: &str = "state";
    let (open, closed) = todo.split();
    let keywords: Vec<&String> = open.iter().chain(closed).collect();

    let inner = keywords
        .iter()
        .map(|keyword| keyword.chars().count() + 6)
        .chain(std::iter::once(PROMPT.len()))
        .max()
        .unwrap_or(0);

    let rule: String = "─".repeat(inner);
    let mut out = format!("    ┌{rule}┐\n    │{PROMPT:<inner$}│\n");
    for keyword in keywords {
        let padding = inner - keyword.chars().count() - 6;
        out.push_str(&format!("    │   {keyword}{}   │\n", " ".repeat(padding)));
    }
    out.push_str(&format!("    └{rule}┘"));
    out
}

const BODY: &str = include_str!("tutor.md");

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(sequence: &str) -> String {
        let todo = Todo::parse(sequence).expect("the sequence parses");
        let today = Date::new(2026, 9, 14).expect("a real day");
        text(
            &Words::of(&todo),
            &todo,
            today,
            Path::new("/tutor"),
            Path::new("/tutor/journal"),
            Path::new("/tutor/midjournal.conf"),
        )
        .expect("the tutor renders")
    }

    #[test]
    fn nothing_is_left_for_the_reader_to_substitute() {
        let text = rendered("TODO IN-PROGRESS WAITING | DONE CANCELLED");
        // `{{carry}}` is the one pair of braces meant to survive, being the
        // template field the tutor explains.
        assert_eq!(text.matches("{{").count(), 1);
        assert!(text.contains("A template with no `{{carry}}`"));
        assert!(text.contains("2026-09-13"));
        assert!(text.contains("│   IN-PROGRESS   │"));
    }

    #[test]
    fn a_two_keyword_sequence_still_fills_every_role() {
        let todo = Todo::parse("TODO | DONE").expect("the sequence parses");
        let words = Words::of(&todo);

        assert_eq!(words.doing, "TODO");
        assert_eq!(words.waiting, "TODO");
        assert_eq!(words.dropped, "DONE");
        assert_eq!(words.cycle, "DONE, TODO, DONE, TODO");
        assert_eq!(rendered("TODO | DONE").matches("{{").count(), 1);
    }

    #[test]
    fn the_history_runs_up_to_yesterday() {
        let today = Date::new(2026, 9, 14).expect("a real day");
        let todo = Todo::parse(DEFAULT).expect("the sequence parses");
        let days = history(&Words::of(&todo), today).expect("the history renders");

        assert_eq!(days.len(), HISTORY as usize);
        assert_eq!(days[0].0, Date::new(2026, 9, 10).expect("a real day"));
        assert_eq!(
            days[HISTORY as usize - 1].0,
            Date::new(2026, 9, 13).unwrap()
        );

        let last = &days[HISTORY as usize - 1].1;
        for marker in ["[5]", ":work:", ">2026-09-20", "+1m", "- [x]", "- [ ]"] {
            assert!(last.contains(marker), "yesterday is missing {marker}");
        }
    }

    const DEFAULT: &str = "TODO IN-PROGRESS WAITING | DONE CANCELLED";
}
