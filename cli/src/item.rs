use std::fmt;
use std::ops::Range;

use jiff::civil::{Date, Time};
use jiff::Span;

use crate::day;

pub const DEFAULT_TODO: &str = "TODO IN-PROGRESS WAITING | DONE CANCELLED";

/// The keyword sequence, the way org writes it: the states an item can be in,
/// with `|` dividing the ones that are still work from the ones that are not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Todo {
    keywords: Vec<String>,
    /// How many of `keywords` are open. The rest are closed.
    open: usize,
}

impl Todo {
    pub fn parse(sequence: &str) -> Result<Self, String> {
        let (before, after) = sequence.split_once('|').ok_or_else(|| {
            format!(
                "the todo sequence `{sequence}` has no `|`. It divides the states \
                 that are still work from the ones that are not, as in `{DEFAULT_TODO}`"
            )
        })?;

        let open: Vec<String> = before.split_whitespace().map(str::to_string).collect();
        let closed: Vec<String> = after.split_whitespace().map(str::to_string).collect();

        if open.is_empty() || closed.is_empty() {
            return Err(format!(
                "the todo sequence `{sequence}` needs a keyword on each side of the `|`"
            ));
        }

        let count = open.len();
        let mut keywords = open;
        keywords.extend(closed);

        if let Some(twice) = keywords
            .iter()
            .enumerate()
            .find(|(at, word)| keywords[..*at].contains(word))
        {
            return Err(format!(
                "the todo sequence `{sequence}` names `{}` twice",
                twice.1
            ));
        }

        Ok(Self {
            keywords,
            open: count,
        })
    }

    fn state(&self, word: &str) -> Option<State> {
        let rank = self.keywords.iter().position(|keyword| keyword == word)?;
        Some(State {
            keyword: self.keywords[rank].clone(),
            closed: rank >= self.open,
            rank,
        })
    }

    /// The first keyword of either kind. It is what `- [ ]` and `- [x]` stand
    /// for, the checkbox saying only whether the item is work or not, and it is
    /// what a finished repeat returns to.
    pub fn first(&self, closed: bool) -> State {
        let rank = if closed { self.open } else { 0 };
        State {
            keyword: self.keywords[rank].clone(),
            closed,
            rank,
        }
    }

    /// The open keywords and the closed ones, each in the order written.
    pub fn split(&self) -> (&[String], &[String]) {
        self.keywords.split_at(self.open)
    }

    pub fn sequence(&self) -> String {
        let (open, closed) = self.split();
        format!("{} | {}", open.join(" "), closed.join(" "))
    }
}

impl Default for Todo {
    fn default() -> Self {
        Self::parse(DEFAULT_TODO).expect("the built in sequence parses")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub keyword: String,
    /// Written to the right of the `|`, so it is not work any more.
    pub closed: bool,
    /// Where it sits in the sequence, which is the order the agenda sorts in.
    pub rank: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Repeat {
    pub count: i64,
    pub unit: Unit,
}

impl Repeat {
    pub fn after(self, date: Date) -> Result<Date, String> {
        let span = match self.unit {
            Unit::Day => Span::new().days(self.count),
            Unit::Week => Span::new().weeks(self.count),
            Unit::Month => Span::new().months(self.count),
            Unit::Year => Span::new().years(self.count),
        };
        date.checked_add(span)
            .map_err(|error| format!("cannot advance {date} by {self}: {error}"))
    }
}

impl fmt::Display for Repeat {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let unit = match self.unit {
            Unit::Day => "day",
            Unit::Week => "week",
            Unit::Month => "month",
            Unit::Year => "year",
        };
        write!(out, "{} {unit}", self.count)?;
        if self.count != 1 {
            out.write_str("s")?;
        }
        Ok(())
    }
}

/// `15:00`, or `15:00-17:00` when the item says how long it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub from: Time,
    pub to: Option<Time>,
}

impl fmt::Display for Clock {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{:02}:{:02}", self.from.hour(), self.from.minute())?;
        if let Some(to) = self.to {
            write!(out, "-{:02}:{:02}", to.hour(), to.minute())?;
        }
        Ok(())
    }
}

/// A date on an item, the time of day if it has one, and the repeat that moves
/// it. A repeat cannot exist without a date, because there would be nothing for
/// it to advance. Both `>` and `!` markers read as one of these; only a `>` one
/// ever carries a repeat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    pub date: Date,
    pub clock: Option<Clock>,
    pub repeat: Option<Repeat>,
    span: Range<usize>,
}

impl Stamp {
    fn write(&self, sigil: char) -> String {
        match self.clock {
            Some(clock) => format!("{sigil}{} {clock}", day::iso(self.date)),
            None => format!("{sigil}{}", day::iso(self.date)),
        }
    }
}

/// `15:00` or `15:00-17:00`, and nothing else. A bare number is a number.
pub fn clock(word: &str) -> Option<Clock> {
    let one = |text: &str| -> Option<Time> {
        let (hour, minute) = text.split_once(':')?;
        let hour: i8 = hour.parse().ok()?;
        let minute: i8 = minute.parse().ok()?;
        (text.len() == 5 && hour < 24 && minute < 60)
            .then(|| Time::new(hour, minute, 0, 0).ok())
            .flatten()
    };

    match word.split_once('-') {
        Some((from, to)) => Some(Clock {
            from: one(from)?,
            to: Some(one(to)?),
        }),
        None => Some(Clock {
            from: one(word)?,
            to: None,
        }),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: usize,
    pub line: String,
    pub name: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub state: State,
    pub priority: Option<char>,
    pub scheduled: Option<Stamp>,
    pub deadline: Option<Stamp>,
    pub tags: Vec<String>,
    pub title: String,
    /// The items nested inside this one's block. A closed parent can hold an
    /// open child, and the child is still work.
    pub children: Vec<Item>,
    /// Written as `[ ]` rather than as a keyword. Kept so a state this program
    /// changes goes back in the form it was written in.
    checkbox: bool,
    lines: Vec<String>,
    state_span: Range<usize>,
}

impl Item {
    pub fn render(&self) -> String {
        let mut first = self.lines[0].clone();

        // Rightmost first, then the state last. Every splice can change the
        // line's length, and that would move anything still to its right.
        let mut stamps: Vec<(char, &Stamp)> = Vec::new();
        if let Some(scheduled) = &self.scheduled {
            stamps.push(('>', scheduled));
        }
        if let Some(deadline) = &self.deadline {
            stamps.push(('!', deadline));
        }
        stamps.sort_by_key(|(_, stamp)| std::cmp::Reverse(stamp.span.start));
        for (sigil, stamp) in stamps {
            first.replace_range(stamp.span.clone(), &stamp.write(sigil));
        }

        let state = if self.checkbox {
            if self.state.closed { "[x]" } else { "[ ]" }.to_string()
        } else {
            self.state.keyword.clone()
        };
        first.replace_range(self.state_span.clone(), &state);

        let mut out = vec![first];
        out.extend(self.lines[1..].iter().cloned());
        out.join("\n")
    }

    pub fn due(&self, on: Date) -> bool {
        self.scheduled
            .as_ref()
            .is_none_or(|scheduled| scheduled.date <= on)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub heading: Option<Heading>,
    pub items: Vec<Item>,
}

/// A note read as the items it holds, in document order, each under the heading
/// it sits below. Tags on a heading reach every item under it, and every
/// heading below it. A group with no items is not returned.
pub fn read(note: &str, todo: &Todo) -> Vec<Group> {
    let lines: Vec<&str> = note.lines().collect();
    let mut groups: Vec<Group> = vec![Group {
        heading: None,
        items: Vec::new(),
    }];
    let mut open: Vec<Heading> = Vec::new();
    let mut index = 0;

    while index < lines.len() {
        if let Some(mut heading) = heading(lines[index]) {
            while open
                .last()
                .is_some_and(|above| above.level >= heading.level)
            {
                open.pop();
            }
            if let Some(above) = open.last() {
                let mut inherited = above.tags.clone();
                inherited.retain(|tag| !heading.tags.contains(tag));
                inherited.extend(heading.tags);
                heading.tags = inherited;
            }
            open.push(heading.clone());
            groups.push(Group {
                heading: Some(heading),
                items: Vec::new(),
            });
            index += 1;
            continue;
        }

        let Some((mut item, end)) = item(&lines, index, todo) else {
            index += 1;
            continue;
        };

        if let Some(heading) = open.last() {
            lend(&mut item, &heading.tags);
        }

        groups
            .last_mut()
            .expect("the list is seeded with one group and only grows")
            .items
            .push(item);
        index = end;
    }

    groups.retain(|group| !group.items.is_empty());
    groups
}

/// Tags a heading gives to an item and to everything nested inside it. An item
/// that already carries the tag keeps its own position in the list.
fn lend(item: &mut Item, tags: &[String]) {
    let mut given: Vec<String> = tags.to_vec();
    for own in item.tags.drain(..) {
        if !given.contains(&own) {
            given.push(own);
        }
    }
    item.tags = given;

    for child in &mut item.children {
        lend(child, tags);
    }
}

/// Every item in a run of lines, in document order, nested items held by the
/// item whose block they sit in.
fn items(lines: &[&str], todo: &Todo) -> Vec<Item> {
    let mut found = Vec::new();
    let mut index = 0;

    while index < lines.len() {
        match item(lines, index, todo) {
            Some((found_item, end)) => {
                found.push(found_item);
                index = end;
            }
            None => index += 1,
        }
    }

    found
}

fn heading(line: &str) -> Option<Heading> {
    let level = line.len() - line.trim_start_matches('#').len();
    if !(1..=6).contains(&level) || !line[level..].starts_with(' ') {
        return None;
    }

    let mut tags = Vec::new();
    let mut name = String::new();
    for word in words(line).into_iter().skip(1) {
        match tag_run(&line[word.clone()]) {
            Some(found) => tags.extend(found),
            None => {
                if !name.is_empty() {
                    name.push(' ');
                }
                name.push_str(&line[word]);
            }
        }
    }

    Some(Heading {
        level,
        line: line.trim_end().to_string(),
        name,
        tags,
    })
}

struct Mark {
    state: State,
    indent: usize,
    span: Range<usize>,
    checkbox: bool,
}

/// The item at `start`, and the line after the block it took with it. The block
/// is every following line that is blank or indented further than the item,
/// dedented to the left margin.
fn item(lines: &[&str], start: usize, todo: &Todo) -> Option<(Item, usize)> {
    let mark = mark(lines[start], todo)?;

    let mut end = start + 1;
    while end < lines.len() {
        let line = lines[end];
        if line.trim().is_empty() || indentation(line) > mark.indent {
            end += 1;
        } else {
            break;
        }
    }

    let mut last = end;
    while last > start + 1 && lines[last - 1].trim().is_empty() {
        last -= 1;
    }

    let block: Vec<String> = lines[start..last]
        .iter()
        .map(|line| dedent(line, mark.indent).to_string())
        .collect();

    let first = &block[0];
    let state_span = mark.span.start - mark.indent..mark.span.end - mark.indent;
    let mut priority = None;
    let mut scheduled = None;
    let mut repeat = None;
    let mut tags = Vec::new();
    let mut title = String::new();

    let mut deadline = None;
    let after: Vec<Range<usize>> = words(first)
        .into_iter()
        .filter(|word| word.start >= state_span.end)
        .collect();
    let mut position = 0;

    while position < after.len() {
        let word = after[position].clone();
        let text = &first[word.clone()];
        position += 1;

        if position == 1 {
            if let Some(letter) = priority_of(text) {
                priority = Some(letter);
                continue;
            }
        }
        if let Some(found) = tag_run(text) {
            tags.extend(found);
            continue;
        }

        // `>2026-10-01 15:00-17:00` is two words to a scanner and one marker to
        // a reader, so a time immediately after a date joins it.
        if let Some(sigil) = text.chars().next().filter(|sigil| "<>!".contains(*sigil)) {
            if let Some(date) = day::written(&text[sigil.len_utf8()..]) {
                let mut span = word;
                let mut at = None;
                if let Some(next) = after.get(position) {
                    if let Some(found) = clock(&first[next.clone()]) {
                        at = Some(found);
                        span.end = next.end;
                        position += 1;
                    }
                }
                match sigil {
                    '!' => deadline = Some((date, at, span)),
                    _ => scheduled = Some((date, at, span)),
                }
                continue;
            }
        }
        if let Some(found) = repeat_of(text) {
            repeat = Some(found);
            continue;
        }

        if !title.is_empty() {
            title.push(' ');
        }
        title.push_str(text);
    }

    Some((
        Item {
            state: mark.state,
            priority,
            scheduled: scheduled.map(|(date, clock, span)| Stamp {
                date,
                clock,
                repeat,
                span,
            }),
            deadline: deadline.map(|(date, clock, span)| Stamp {
                date,
                clock,
                repeat: None,
                span,
            }),
            tags,
            title,
            children: items(
                &block[1..].iter().map(String::as_str).collect::<Vec<_>>(),
                todo,
            ),
            checkbox: mark.checkbox,
            lines: block,
            state_span,
        },
        end,
    ))
}

/// A bullet followed by a state, written either as a keyword from the sequence
/// or as the `[ ]` shorthand.
fn mark(line: &str, todo: &Todo) -> Option<Mark> {
    let indent = indentation(line);
    let rest = &line[indent..];
    let bullet = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "))?;
    let start = indent + (rest.len() - bullet.len());

    if let Some(box_rest) = bullet.strip_prefix('[') {
        let inside = box_rest.chars().next()?;
        if !box_rest[inside.len_utf8()..].starts_with(']') {
            return None;
        }
        let closed = match inside {
            ' ' => false,
            'x' | 'X' => true,
            _ => return None,
        };
        return Some(Mark {
            state: todo.first(closed),
            indent,
            span: start..start + 2 + inside.len_utf8(),
            checkbox: true,
        });
    }

    let word = bullet
        .find(char::is_whitespace)
        .map_or(bullet.len(), |offset| offset);
    let state = todo.state(&bullet[..word])?;
    Some(Mark {
        state,
        indent,
        span: start..start + word,
        checkbox: false,
    })
}

/// `[5]` down to `[0]`, five being the one to do first. An item with no
/// priority is not the lowest, it is the ordinary one, which is what
/// `agenda::rank` reads this for.
fn priority_of(word: &str) -> Option<char> {
    let inner = word.strip_prefix('[')?.strip_suffix(']')?;
    let mut digits = inner.chars();
    let single = digits.next()?;
    (digits.next().is_none() && single.is_ascii_digit()).then_some(single)
}

/// `:infra:` or `:infra:urgent:`, the shape org writes tags in. Every part must
/// be filled, which is what keeps `::std::` in a sentence from reading as one.
fn tag_run(word: &str) -> Option<Vec<String>> {
    let inner = word.strip_prefix(':')?.strip_suffix(':')?;
    if inner.is_empty() {
        return None;
    }

    let mut tags = Vec::new();
    for part in inner.split(':') {
        let usable = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-';
        if part.is_empty() || !part.bytes().all(|byte| usable(&byte)) {
            return None;
        }
        tags.push(part.to_string());
    }
    Some(tags)
}

fn repeat_of(word: &str) -> Option<Repeat> {
    let rest = word.strip_prefix('+')?;
    let unit = rest.chars().last()?;
    let count: i64 = rest[..rest.len() - unit.len_utf8()].parse().ok()?;
    if count <= 0 {
        return None;
    }

    let unit = match unit {
        'd' => Unit::Day,
        'w' => Unit::Week,
        'm' => Unit::Month,
        'y' => Unit::Year,
        _ => return None,
    };
    Some(Repeat { count, unit })
}

fn words(line: &str) -> Vec<Range<usize>> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index].is_ascii_whitespace() {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        found.push(start..index);
    }

    found
}

fn indentation(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

fn dedent(line: &str, indent: usize) -> &str {
    if line.trim().is_empty() {
        return "";
    }
    &line[indent.min(indentation(line))..]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn todo() -> Todo {
        Todo::default()
    }

    fn only(note: &str) -> Item {
        let groups = read(note, &todo());
        assert_eq!(groups.len(), 1, "expected one group in {note:?}");
        assert_eq!(groups[0].items.len(), 1, "expected one item in {note:?}");
        groups[0].items[0].clone()
    }

    fn date(year: i16, month: i8, day: i8) -> Date {
        Date::new(year, month, day).unwrap()
    }

    #[test]
    fn a_sequence_divides_the_work_from_the_rest() {
        let todo = Todo::parse("TODO NEXT WAITING | DONE CANCELLED").unwrap();
        assert_eq!(todo.sequence(), "TODO NEXT WAITING | DONE CANCELLED");

        assert!(!todo.state("TODO").unwrap().closed);
        assert!(!todo.state("WAITING").unwrap().closed);
        assert!(todo.state("DONE").unwrap().closed);
        assert!(todo.state("CANCELLED").unwrap().closed);
        assert_eq!(todo.state("MAYBE"), None);
        assert_eq!(todo.state("todo"), None);
    }

    #[test]
    fn a_sequence_that_cannot_work_says_why() {
        for (sequence, wanted) in [
            ("TODO DONE", "has no `|`"),
            ("| DONE", "on each side"),
            ("TODO |", "on each side"),
            ("TODO DONE | DONE", "twice"),
        ] {
            let error = Todo::parse(sequence).unwrap_err();
            assert!(error.contains(wanted), "{sequence}: {error}");
        }
    }

    #[test]
    fn a_keyword_is_the_state_and_the_checkbox_is_shorthand_for_two_of_them() {
        assert_eq!(only("- TODO write it").state.keyword, "TODO");
        assert_eq!(only("- WAITING on alice").state.keyword, "WAITING");
        assert_eq!(only("- CANCELLED never mind").state.keyword, "CANCELLED");
        assert_eq!(only("- [ ] write it").state.keyword, "TODO");
        assert_eq!(only("- [x] wrote it").state.keyword, "DONE");
        assert_eq!(only("- [X] wrote it").state.keyword, "DONE");

        for line in [
            "- Next week we ship",
            "- plain bullet",
            "- [-] gone",
            "- [>] gone",
        ] {
            assert!(read(line, &todo()).is_empty(), "{line}");
        }
    }

    #[test]
    fn a_custom_sequence_replaces_the_built_in_one() {
        let todo = Todo::parse("ACTIVE | SHIPPED").unwrap();
        let groups = read("- ACTIVE build it\n- TODO not a keyword here\n", &todo);
        assert_eq!(groups[0].items.len(), 1);
        assert_eq!(groups[0].items[0].state.keyword, "ACTIVE");
        assert_eq!(groups[0].items[0].title, "build it");
    }

    #[test]
    fn markers_come_off_the_title_and_the_line_stays_whole() {
        let item = only("- TODO [5] pay rent :home:bills: >2026-10-01 +1m");
        assert_eq!(item.title, "pay rent");
        assert_eq!(item.priority, Some('5'));
        assert_eq!(item.tags, vec!["home", "bills"]);

        let scheduled = item.scheduled.clone().unwrap();
        assert_eq!(scheduled.date, date(2026, 10, 1));
        assert_eq!(
            scheduled.repeat,
            Some(Repeat {
                count: 1,
                unit: Unit::Month
            })
        );
        assert_eq!(
            item.render(),
            "- TODO [5] pay rent :home:bills: >2026-10-01 +1m"
        );
    }

    #[test]
    fn a_time_joins_the_date_in_front_of_it() {
        let item = only("- TODO pay rent >2026-10-01 15:00-17:00 +1m");
        assert_eq!(item.title, "pay rent");

        let scheduled = item.scheduled.clone().unwrap();
        assert_eq!(scheduled.date, date(2026, 10, 1));
        assert_eq!(
            scheduled.clock.map(|clock| clock.to_string()),
            Some("15:00-17:00".to_string())
        );
        assert_eq!(item.render(), "- TODO pay rent >2026-10-01 15:00-17:00 +1m");

        let one = only("- TODO standup >2026-10-01 09:30");
        assert_eq!(
            one.scheduled.unwrap().clock.map(|clock| clock.to_string()),
            Some("09:30".to_string())
        );
    }

    #[test]
    fn a_deadline_is_its_own_marker() {
        let item = only("- TODO ship it >2026-10-01 !2026-10-05");
        assert_eq!(item.title, "ship it");
        assert_eq!(item.scheduled.clone().unwrap().date, date(2026, 10, 1));

        let deadline = item.deadline.clone().unwrap();
        assert_eq!(deadline.date, date(2026, 10, 5));
        assert_eq!(deadline.repeat, None);
        assert_eq!(item.render(), "- TODO ship it >2026-10-01 !2026-10-05");
    }

    #[test]
    fn both_markers_survive_a_state_that_changes_length() {
        let mut item = only("- TODO ship it >2026-10-01 09:00 !2026-10-05 17:00");
        item.state = Todo::default().state("CANCELLED").unwrap();
        assert_eq!(
            item.render(),
            "- CANCELLED ship it >2026-10-01 09:00 !2026-10-05 17:00"
        );
    }

    #[test]
    fn a_number_that_is_not_a_clock_stays_in_the_title() {
        let item = only("- TODO bump it to >2026-10-01 1.2.3 for the release");
        assert_eq!(item.title, "bump it to 1.2.3 for the release");
        assert_eq!(item.scheduled.unwrap().clock, None);

        for word in ["1500", "25:00", "9:30", "15:60", "15:00-"] {
            assert_eq!(clock(word), None, "{word}");
        }
    }

    #[test]
    fn a_repeat_needs_a_date_to_advance() {
        let item = only("- TODO water the plants +3d");
        assert_eq!(item.scheduled, None);
        assert_eq!(item.title, "water the plants");
    }

    #[test]
    fn prose_that_looks_like_a_marker_is_left_alone() {
        let item = only("- TODO read ::std::fmt and the 3:4:5 ratio, see > there");
        assert!(item.tags.is_empty());
        assert_eq!(item.scheduled, None);
        assert_eq!(item.priority, None);
        assert_eq!(
            item.title,
            "read ::std::fmt and the 3:4:5 ratio, see > there"
        );
    }

    #[test]
    fn a_priority_counts_only_in_the_position_org_puts_it() {
        assert_eq!(only("- TODO [5] first").priority, Some('5'));
        assert_eq!(only("- TODO not [5] first").priority, None);
        assert_eq!(only("- TODO [A] a letter is not a rank").priority, None);
        assert_eq!(only("- TODO [12] two digits").priority, None);
    }

    #[test]
    fn a_heading_lends_its_tags_down_the_tree() {
        let note = "\
## nixos :home:

- TODO pin the kernel

### boot :urgent:

- TODO shrink the initrd :home:

## open-lavatory :infra:

- TODO write the retry test
";
        let groups = read(note, &todo());
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].heading.as_ref().unwrap().name, "nixos");
        assert_eq!(groups[0].items[0].tags, vec!["home"]);
        assert_eq!(groups[1].items[0].tags, vec!["home", "urgent"]);
        assert_eq!(groups[2].items[0].tags, vec!["infra"]);
    }

    #[test]
    fn items_above_the_first_heading_keep_their_own_group() {
        let groups = read(
            "- TODO loose\n\n## later\n\n- TODO under a heading\n",
            &todo(),
        );
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].heading, None);
        assert_eq!(groups[1].heading.as_ref().unwrap().name, "later");
    }

    #[test]
    fn a_block_takes_its_children_and_dedents_to_the_margin() {
        let note = "\
- DONE ship it
    - TODO the deep one :infra: >2026-09-20
        - why it is not done
- back at the top
";
        let groups = read(note, &todo());
        assert_eq!(groups[0].items.len(), 1);
        let parent = &groups[0].items[0];
        assert_eq!(parent.state.keyword, "DONE");
        assert_eq!(parent.title, "ship it");
        assert_eq!(parent.children.len(), 1);
        assert_eq!(parent.children[0].title, "the deep one");
        assert_eq!(parent.children[0].tags, vec!["infra"]);
    }

    #[test]
    fn a_changed_state_goes_back_in_the_form_it_was_written_in() {
        let mut keyword = only("- DONE pay rent >2026-10-01 +1m");
        keyword.state = todo().first(false);
        keyword.scheduled.as_mut().unwrap().date = date(2026, 11, 1);
        assert_eq!(keyword.render(), "- TODO pay rent >2026-11-01 +1m");

        let mut checkbox = only("- [x] pay rent >2026-10-01 +1m");
        checkbox.state = todo().first(false);
        checkbox.scheduled.as_mut().unwrap().date = date(2026, 11, 1);
        assert_eq!(checkbox.render(), "- [ ] pay rent >2026-11-01 +1m");
    }

    #[test]
    fn a_longer_keyword_does_not_move_the_date_it_is_written_before() {
        let mut item = only("- TODO pay rent >2026-10-01 +1m");
        item.state = Todo::default().state("CANCELLED").unwrap();
        assert_eq!(item.render(), "- CANCELLED pay rent >2026-10-01 +1m");
    }

    #[test]
    fn a_month_lands_on_the_last_day_it_can() {
        let month = Repeat {
            count: 1,
            unit: Unit::Month,
        };
        assert_eq!(month.after(date(2026, 1, 31)).unwrap(), date(2026, 2, 28));
        assert_eq!(month.after(date(2026, 10, 1)).unwrap(), date(2026, 11, 1));
    }

    #[test]
    fn due_reads_the_date_and_nothing_else() {
        assert!(only("- TODO no date").due(date(2026, 9, 14)));
        assert!(only("- TODO soon >2026-09-14").due(date(2026, 9, 14)));
        assert!(!only("- TODO later >2026-09-15").due(date(2026, 9, 14)));
    }
}
