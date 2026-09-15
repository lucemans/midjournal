mod agenda;
mod carry;
mod config;
mod day;
mod github;
mod item;
mod note;
mod phrase;
mod record;
mod template;
mod token;
mod tutor;

use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use config::Config;

const USAGE: &str = "\
midjournal, a journal that opens today's file in one word

usage:
  today                     open today's note in $EDITOR
  midjournal today          the same thing
  midjournal yesterday      and the day before it
  midjournal tomorrow       and the day after
  midjournal <day> --path   create that note if it is missing, print its path
  midjournal agenda [day]   the open items in a day's note, oldest first
                            --tag <name> keeps only the items carrying it
  midjournal tutor          a sandbox journal and a walkthrough, in $EDITOR
  midjournal info [--json]  the resolved configuration and today's note
  midjournal show <id>      the most recent record for a token target
  midjournal find [text]    records whose title or id matches, newest first
  midjournal tokens <path>  the tokens in a note, and what is known about each
                            a path of `-` reads the note from stdin
  midjournal record         append json records from stdin, and offer their tokens
  midjournal sync [day]     pull a day of github activity into its note

A <day> is `today`, `yesterday`, `tomorrow`, or a date: 2026-08-23, 2026/08/23
and 20260823 all mean the same thing, and the parts need no leading zero.

A day runs from the rollover hour, so `yesterday` before 04:00 is the day
before the one on the clock.

Nothing here runs git, and nothing rewrites a note that already exists.
";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("midjournal: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();

    match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => {
            emit(USAGE);
            Ok(())
        }
        Some("--version") => {
            emit(&format!("midjournal {}\n", env!("CARGO_PKG_VERSION")));
            Ok(())
        }
        Some(named @ ("today" | "yesterday" | "tomorrow")) => open_day(named, &rest),
        Some("agenda") => show_agenda(&rest),
        Some("tutor") => open_tutor(&rest),
        Some("date") => date(&rest),
        Some("info") => info(&rest),
        Some("show") => show(&rest),
        Some("find") => find(&rest),
        Some("tokens") => tokens(&rest),
        Some("record") => take(&rest),
        Some("sync") => sync(&rest),
        Some(other) => Err(format!(
            "unknown subcommand `{other}`, try `midjournal --help`"
        )),
    }
}

fn open_day(named: &str, args: &[&str]) -> Result<(), String> {
    let print_path = match args {
        [] => false,
        ["--path"] => true,
        [unknown, ..] => return Err(format!("unknown option `{unknown}` for `{named}`")),
    };

    let config = Config::load()?;
    let date = day::parse(named, config.rollover_hour)?;
    let path = ensure_note(&config, date)?;

    if print_path {
        emit(&format!("{}\n", path.display()));
        return Ok(());
    }

    let editor = std::env::var("EDITOR")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or("EDITOR is unset, so there is nothing to open the note with")?;

    let mut parts = editor.split_whitespace();
    let program = parts.next().expect("a non empty EDITOR has a first word");
    let error = Command::new(program)
        .args(parts)
        .arg(&path)
        .current_dir(&config.directory)
        .exec();

    Err(format!("cannot run `{editor}`: {error}"))
}

/// A journal that is not yours, with a walkthrough written against the keywords
/// you have configured, so nothing in it has to be translated before it is
/// typed. It is left on disk between runs, so leaving halfway through and
/// coming back resumes where you stopped.
fn open_tutor(args: &[&str]) -> Result<(), String> {
    let print_path = match args {
        [] => false,
        ["--path"] => true,
        [unknown, ..] => return Err(format!("unknown option `{unknown}` for `tutor`")),
    };

    let config = Config::load()?;
    let date = day::current(config.rollover_hour)?;
    let sandbox = tutor::lay_out(&config.todo, config.rollover_hour, date)?;
    let note = ensure_note(&sandbox.settings, date)?;

    if print_path {
        emit(&format!(
            "{}\n{}\n",
            sandbox.tutor.display(),
            note.display()
        ));
        return Ok(());
    }

    let editor = std::env::var("EDITOR")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or("EDITOR is unset, so there is nothing to open the tutor with")?;

    eprintln!("midjournal: the tutor is at {}", sandbox.root.display());

    let mut parts = editor.split_whitespace();
    let program = parts.next().expect("a non empty EDITOR has a first word");
    let error = Command::new(program)
        .args(parts)
        .arg(&sandbox.tutor)
        .arg(&note)
        // Every `midjournal` run from inside the editor has to land in the
        // sandbox, or the walkthrough would be editing the reader's own notes.
        .env(
            "MIDJOURNAL_CONFIG",
            sandbox
                .settings
                .source
                .as_deref()
                .expect("the sandbox names its own config"),
        )
        .env("PATH", reachable()?)
        .current_dir(&sandbox.root)
        .exec();

    Err(format!("cannot run `{editor}`: {error}"))
}

/// `PATH` with this binary's own directory in front. The tutor tells the reader
/// to type `midjournal`, and the one they get has to be the one that opened the
/// tutor, whether that is the installed copy or a build out of a working tree.
fn reachable() -> Result<String, String> {
    let binary = std::env::current_exe()
        .map_err(|error| format!("cannot find the running binary: {error}"))?;
    let directory = binary
        .parent()
        .ok_or("the running binary has no directory")?
        .to_path_buf();

    let mut places = vec![directory.clone()];
    places.extend(
        std::env::var_os("PATH")
            .iter()
            .flat_map(std::env::split_paths),
    );
    places.dedup();

    std::env::join_paths(places)
        .map_err(|error| format!("cannot put {} on PATH: {error}", directory.display()))?
        .into_string()
        .map_err(|_| "PATH is not valid unicode".to_string())
}

fn show_agenda(args: &[&str]) -> Result<(), String> {
    let mut named = "today";
    let mut tag = None;
    let mut rest = args.iter();

    while let Some(argument) = rest.next() {
        match *argument {
            "--tag" => tag = Some(*rest.next().ok_or("`--tag` wants a name")?),
            other if other.starts_with("--") => {
                return Err(format!("unknown option `{other}` for `agenda`"))
            }
            other => named = other,
        }
    }

    let config = Config::load()?;
    let date = day::parse(named, config.rollover_hour)?;
    let entries = agenda::read(&config, date, tag)?;
    emit(&agenda::format(&entries, date));
    Ok(())
}

/// `midjournal date "from friday monthly"` prints the markers that phrase
/// means, so the editor does not need a second date parser to agree with.
fn date(args: &[&str]) -> Result<(), String> {
    let mut as_json = false;
    let mut said = Vec::new();

    for argument in args {
        match *argument {
            "--json" => as_json = true,
            other => said.push(other),
        }
    }

    let config = Config::load()?;
    let today = day::current(config.rollover_hour)?;
    let found = phrase::read(&said.join(" "), today)?;

    if as_json {
        let mut out = String::from("{");
        json_field(&mut out, "marker", &json_string(&found.marker()));
        json_field(&mut out, "date", &json_string(&day::iso(found.date)));
        json_field(&mut out, "reads", &json_string(&found.describe()));
        json_field(&mut out, "certain", &found.certain.to_string());
        json_field(
            &mut out,
            "dropped",
            &found
                .dropped
                .as_deref()
                .map_or("null".to_string(), json_string),
        );
        out.truncate(out.trim_end_matches(',').len());
        out.push_str("}\n");
        emit(&out);
        return Ok(());
    }

    emit(&format!("{}\n", found.marker()));
    if let Some(said) = found.dropped {
        eprintln!("midjournal: kept the day and the time, not the zone `{said}`. An item keeps a wall clock");
    }
    Ok(())
}

fn info(args: &[&str]) -> Result<(), String> {
    let as_json = match args {
        [] => false,
        ["--json"] => true,
        [unknown, ..] => return Err(format!("unknown option `{unknown}` for `info`")),
    };

    let config = Config::load()?;
    let date = day::current(config.rollover_hour)?;
    let path = config.note_path(date);
    let template = template_source(&config)?;

    if as_json {
        let mut out = String::from("{");
        json_field(
            &mut out,
            "directory",
            &json_string(&config::display(&config.directory)),
        );
        json_field(&mut out, "config", &optional_path(config.source.as_deref()));
        json_field(
            &mut out,
            "template",
            &optional_path(config.template.as_deref()),
        );
        json_field(&mut out, "rollover_hour", &config.rollover_hour.to_string());
        json_field(&mut out, "todo", &json_string(&config.todo.sequence()));
        json_field(&mut out, "date", &json_string(&day::iso(date)));
        json_field(&mut out, "weekday", &json_string(day::weekday(date)));
        json_field(&mut out, "week", &day::iso_week(date).to_string());
        json_field(&mut out, "path", &json_string(&config::display(&path)));
        json_field(&mut out, "exists", &path.is_file().to_string());
        json_field(
            &mut out,
            "carries",
            &template::carries(&template).to_string(),
        );
        json_field(
            &mut out,
            "github_token_file",
            &optional_path(config.github_token_file.as_deref()),
        );
        json_field(
            &mut out,
            "github_token",
            &json_string(config.github_token_state()),
        );
        out.truncate(out.trim_end_matches(',').len());
        out.push_str("}\n");
        emit(&out);
        return Ok(());
    }

    let report = format!(
        "directory     {}\n\
         config        {}\n\
         template      {}\n\
         rollover      {:02}:00\n\
         todo          {}\n\
         today         {} ({}, week {})\n\
         note          {}\n\
         state         {}\n\
         carry         {}\n\
         github        {}\n",
        config.directory.display(),
        config
            .source
            .as_deref()
            .map_or("none, using defaults".to_string(), config::display),
        config
            .template
            .as_deref()
            .map_or("built in".to_string(), config::display),
        config.rollover_hour,
        config.todo.sequence(),
        day::iso(date),
        day::weekday(date),
        day::iso_week(date),
        path.display(),
        if path.is_file() {
            "written"
        } else {
            "not created yet"
        },
        if template::carries(&template) {
            "on, the template has {{carry}}"
        } else {
            "off, the template has no {{carry}}"
        },
        match config.github_token_file.as_deref() {
            None => config.github_token_state().to_string(),
            Some(path) => format!("{}  {}", config.github_token_state(), path.display()),
        },
    );
    emit(&report);
    Ok(())
}

fn emit(text: &str) {
    let _ = std::io::stdout().write_all(text.as_bytes());
}

fn ensure_note(config: &Config, date: jiff::civil::Date) -> Result<PathBuf, String> {
    let directory = config.day_directory(date);
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("cannot create {}: {error}", directory.display()))?;

    let path = config.note_path(date);
    if path.exists() {
        return Ok(path);
    }

    let source = template_source(config)?;
    let carried = if template::carries(&source) {
        match day::previous_note(config, date) {
            Some(previous) => {
                let text = std::fs::read_to_string(&previous)
                    .map_err(|error| format!("cannot read {}: {error}", previous.display()))?;
                carry::render(&text, date, &config.todo)?
            }
            None => String::new(),
        }
    } else {
        String::new()
    };

    let rendered = template::render(&source, date, &carried);

    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => file
            .write_all(rendered.as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(format!("cannot create {}: {error}", path.display())),
    }

    Ok(path)
}

fn template_source(config: &Config) -> Result<String, String> {
    match config.template.as_deref() {
        Some(path) => std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read the template {}: {error}", path.display())),
        None => Ok(template::FALLBACK.to_string()),
    }
}

fn optional_path(path: Option<&Path>) -> String {
    path.map_or_else(
        || "null".to_string(),
        |path| json_string(&config::display(path)),
    )
}

fn json_field(out: &mut String, key: &str, value: &str) {
    out.push_str(&json_string(key));
    out.push(':');
    out.push_str(value);
    out.push(',');
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control < ' ' => out.push_str(&format!("\\u{:04x}", control as u32)),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn show(args: &[&str]) -> Result<(), String> {
    let (id, as_json) = match args {
        [id] => (*id, false),
        [id, "--json"] | ["--json", id] => (*id, true),
        _ => return Err("usage: midjournal show <id> [--json]".to_string()),
    };

    let config = Config::load()?;
    let Some((date, found)) = lookup(&config, id)? else {
        return Err(format!("no record for `{id}` anywhere in the journal"));
    };

    if as_json {
        emit(&format!(
            "{}\n",
            serde_json::to_string(&found).map_err(|error| error.to_string())?
        ));
        return Ok(());
    }

    emit(&format!(
        "{}  {}\n{}\n{}\n{}\n",
        day::iso(date),
        found.kind,
        found.title,
        found.id,
        if found.events.is_empty() {
            found.at.clone()
        } else {
            format!("{}  {}", found.at, found.events.join(", "))
        }
    ));
    Ok(())
}

fn lookup(
    config: &Config,
    id: &str,
) -> Result<Option<(jiff::civil::Date, record::Record)>, String> {
    for date in day::dates_descending(config) {
        let records = record::read_day(&config.activity_path(date))?;
        if let Some(found) = record::latest(records, id) {
            return Ok(Some((date, found)));
        }
    }
    Ok(None)
}

fn find(args: &[&str]) -> Result<(), String> {
    let mut needle = "";
    let mut as_json = false;
    let mut limit = usize::MAX;
    let mut rest = args.iter();

    while let Some(argument) = rest.next() {
        match *argument {
            "--json" => as_json = true,
            "--limit" => {
                limit = rest
                    .next()
                    .and_then(|value| value.parse().ok())
                    .ok_or("`--limit` wants a number")?;
            }
            other if needle.is_empty() && !other.starts_with("--") => needle = other,
            other => return Err(format!("unknown option `{other}` for `find`")),
        }
    }

    let config = Config::load()?;
    let needle = needle.to_lowercase();
    let mut hits = Vec::new();

    'days: for date in day::dates_descending(&config) {
        let mut seen: Vec<String> = Vec::new();
        for found in record::read_day(&config.activity_path(date))?
            .into_iter()
            .rev()
        {
            if seen.contains(&found.id) {
                continue;
            }
            seen.push(found.id.clone());

            if needle.is_empty()
                || found.title.to_lowercase().contains(&needle)
                || found.id.to_lowercase().contains(&needle)
            {
                hits.push((date, found));
                if hits.len() >= limit {
                    break 'days;
                }
            }
        }
    }

    if as_json {
        let mut out = String::from("[");
        for (index, (date, found)) in hits.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&hit_json(*date, &config.note_path(*date), found)?);
        }
        out.push_str("]\n");
        emit(&out);
        return Ok(());
    }

    let mut out = String::new();
    for (date, found) in &hits {
        out.push_str(&format!(
            "{}  {:<7}  {}\n            {}\n",
            day::iso(*date),
            found.kind,
            found.title,
            found.id
        ));
    }
    emit(&out);
    Ok(())
}

fn tokens(args: &[&str]) -> Result<(), String> {
    let path = match args {
        [path] | [path, "--json"] | ["--json", path] => *path,
        _ => return Err("usage: midjournal tokens <path>|- [--json]".to_string()),
    };

    let text = if path == "-" {
        let mut input = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)
            .map_err(|error| format!("cannot read stdin: {error}"))?;
        input
    } else {
        std::fs::read_to_string(path).map_err(|error| format!("cannot read {path}: {error}"))?
    };
    let config = Config::load()?;

    let mut wanted: Vec<(usize, token::Found)> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        for token in token::scan(line) {
            wanted.push((number + 1, token));
        }
    }

    let found = lookup_many(
        &config,
        &wanted
            .iter()
            .map(|(_, token)| token.target.clone())
            .collect::<Vec<_>>(),
    )?;

    let mut out = String::from("[");
    for (index, (line, token)) in wanted.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let target = &token.target;
        out.push_str(&format!(
            "{{{}:{},{}:{},{}:{},{}:{},{}:{},{}:{}",
            json_string("line"),
            line,
            json_string("start"),
            token.whole.start,
            json_string("end"),
            token.whole.end,
            json_string("label_start"),
            token.label.start,
            json_string("label_end"),
            token.label.end,
            json_string("target"),
            json_string(target)
        ));

        match found.iter().find(|(id, _, _)| id == target) {
            Some((_, date, record)) => out.push_str(&format!(
                ",{}:{},{}:{},{}:{},{}:{},{}:{}}}",
                json_string("day"),
                json_string(&day::iso(*date)),
                json_string("kind"),
                json_string(&record.kind),
                json_string("title"),
                json_string(&record.title),
                json_string("events"),
                serde_json::to_string(&record.events).map_err(|error| error.to_string())?,
                json_string("url"),
                match token::url(target, &record.kind) {
                    Some(url) => json_string(&url),
                    None => "null".to_string(),
                }
            )),
            None => out.push('}'),
        }
    }
    out.push_str("]\n");
    emit(&out);
    Ok(())
}

fn lookup_many(
    config: &Config,
    ids: &[String],
) -> Result<Vec<(String, jiff::civil::Date, record::Record)>, String> {
    let mut found: Vec<(String, jiff::civil::Date, record::Record)> = Vec::new();
    if ids.is_empty() {
        return Ok(found);
    }

    for date in day::dates_descending(config) {
        let records = record::read_day(&config.activity_path(date))?;
        for id in ids {
            if found.iter().any(|(seen, _, _)| seen == id) {
                continue;
            }
            if let Some(record) = record::latest(records.clone(), id) {
                found.push((id.clone(), date, record));
            }
        }
        if found.len() == ids.len() {
            break;
        }
    }

    Ok(found)
}

fn hit_json(
    date: jiff::civil::Date,
    note: &Path,
    found: &record::Record,
) -> Result<String, String> {
    let record = serde_json::to_string(found).map_err(|error| error.to_string())?;
    Ok(format!(
        "{{{}:{},{}:{},{}:{},{}:{},{}:{}}}",
        json_string("day"),
        json_string(&day::iso(date)),
        json_string("note"),
        json_string(&config::display(note)),
        json_string("label"),
        json_string(&token::label(&found.id)),
        json_string("url"),
        match token::url(&found.id, &found.kind) {
            Some(url) => json_string(&url),
            None => "null".to_string(),
        },
        json_string("record"),
        record
    ))
}

fn write_records(config: &Config, records: Vec<record::Record>) -> Result<String, String> {
    let mut days: Vec<(jiff::civil::Date, Vec<record::Record>)> = Vec::new();

    for found in records {
        let date = day::of_timestamp(&found.at, config.rollover_hour)?;
        match days.iter_mut().find(|(existing, _)| *existing == date) {
            Some((_, batch)) => batch.push(found),
            None => days.push((date, vec![found])),
        }
    }

    let mut report = String::new();
    for (date, batch) in days {
        let note = ensure_note(config, date)?;
        let written = batch.len();
        let fresh = record::append(&config.activity_path(date), &batch)?;

        let offered: Vec<(String, String)> = fresh
            .iter()
            .map(|id| {
                let kind = batch
                    .iter()
                    .find(|record| &record.id == id)
                    .map_or("", |record| record.kind.as_str());
                (id.clone(), kind.to_string())
            })
            .collect();
        note::append_tokens(&note, &offered)?;

        report.push_str(&format!(
            "{}  {} record{}, {} new token{}\n",
            day::iso(date),
            written,
            if written == 1 { "" } else { "s" },
            fresh.len(),
            if fresh.len() == 1 { "" } else { "s" },
        ));
    }

    Ok(report)
}

fn take(args: &[&str]) -> Result<(), String> {
    if !args.is_empty() {
        return Err("usage: midjournal record < records.jsonl".to_string());
    }

    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)
        .map_err(|error| format!("cannot read stdin: {error}"))?;

    let records: Vec<record::Record> = input
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str(line).map_err(|error| format!("stdin:{}: {error}", index + 1))
        })
        .collect::<Result<_, _>>()?;

    let config = Config::load()?;
    let report = write_records(&config, records)?;
    emit(&report);
    Ok(())
}

fn sync(args: &[&str]) -> Result<(), String> {
    let config = Config::load()?;
    let date = match args {
        [] => day::current(config.rollover_hour)?,
        [given] => day::parse(given, config.rollover_hour)?,
        [_, unknown, ..] => return Err(format!("unknown option `{unknown}` for `sync`")),
    };

    if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        eprintln!("midjournal: syncing {}", day::iso(date));
    }
    let (from, to) = day::window(date, config.rollover_hour)?;
    let fetched = github::fetch(&config, from, to)?;

    let mut report = String::new();
    if fetched.records.is_empty() {
        report.push_str(&format!("{}  nothing on github\n", day::iso(date)));
    } else {
        report.push_str(&write_records(&config, fetched.records)?);
    }

    for (repository, reason) in &fetched.unreadable {
        report.push_str(&format!("            {repository}: {reason}\n"));
    }
    emit(&report);
    Ok(())
}
