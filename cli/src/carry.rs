use jiff::civil::Date;

use crate::item::{self, Item, Todo};

/// What yesterday's note leaves for `into`, grouped under the headings the
/// items came from. A closed item stays behind unless it repeats. A dated item
/// that is not due yet comes along, at the end of its group, out of the way.
pub fn render(note: &str, into: Date, todo: &Todo) -> Result<String, String> {
    let mut groups: Vec<String> = Vec::new();

    for group in item::read(note, todo) {
        let mut carried = Vec::new();
        for candidate in group.items {
            collect(candidate, into, todo, &mut carried)?;
        }

        let (due, later): (Vec<Item>, Vec<Item>) =
            carried.into_iter().partition(|item| item.due(into));
        let lines: Vec<String> = due.iter().chain(&later).map(Item::render).collect();
        if lines.is_empty() {
            continue;
        }

        let mut out = String::new();
        if let Some(heading) = group.heading {
            out.push_str(&heading.line);
            out.push_str("\n\n");
        }
        out.push_str(&lines.join("\n"));
        groups.push(out);
    }

    Ok(groups.join("\n\n"))
}

/// The item if it carries, else whatever inside it does. A block comes across
/// whole, so descending only happens when the item itself stays behind.
fn collect(
    mut candidate: Item,
    into: Date,
    todo: &Todo,
    out: &mut Vec<Item>,
) -> Result<(), String> {
    let children = std::mem::take(&mut candidate.children);

    if advance(&mut candidate, into, todo)? {
        out.push(candidate);
        return Ok(());
    }
    for child in children {
        collect(child, into, todo, out)?;
    }
    Ok(())
}

/// Whether the item carries, having moved its repeat on if it needs to. A
/// repeating item always carries: finishing one occurrence is what schedules
/// the next, so leaving it behind at the closing keyword would end the series.
fn advance(carried: &mut Item, into: Date, todo: &Todo) -> Result<bool, String> {
    let Some(scheduled) = &mut carried.scheduled else {
        return Ok(!carried.state.closed);
    };

    let Some(repeat) = scheduled.repeat else {
        return Ok(!carried.state.closed);
    };

    if carried.state.closed {
        carried.state = todo.first(false);
        // Once for the occurrence just finished, even when it was finished
        // early. Then up to the day being created, but not past it: a daily
        // habit done today is due again tomorrow rather than the day after.
        scheduled.date = repeat.after(scheduled.date)?;
        while scheduled.date < into {
            scheduled.date = repeat.after(scheduled.date)?;
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i16, month: i8, day: i8) -> Date {
        Date::new(year, month, day).unwrap()
    }

    fn carry(note: &str) -> String {
        render(note, day(2026, 9, 14), &Todo::default()).unwrap()
    }

    #[test]
    fn items_arrive_under_the_heading_they_came_from() {
        let note = "\
## widget :infra:

- [x] land the reconnect fix
- [ ] write the retry test
  - blocked on [widget#15](gh:acme/widget#15)
- notes from the call went here

## nixos

- [ ] pin the kernel
";
        assert_eq!(
            carry(note),
            "\
## widget :infra:

- [ ] write the retry test
  - blocked on [widget#15](gh:acme/widget#15)

## nixos

- [ ] pin the kernel"
        );
    }

    #[test]
    fn a_heading_with_nothing_left_under_it_does_not_come_along() {
        let note = "## done with\n\n- [x] all of it\n\n## still open\n\n- [ ] this one\n";
        assert_eq!(carry(note), "## still open\n\n- [ ] this one");
    }

    #[test]
    fn a_closed_keyword_stays_behind_and_an_open_one_comes_along() {
        let note = "\
- CANCELLED gave up on it
- WAITING on alice
- DONE finished it
- TODO mine to do
";
        assert_eq!(carry(note), "- WAITING on alice\n- TODO mine to do");
    }

    #[test]
    fn a_custom_sequence_decides_what_carries() {
        let todo = Todo::parse("ACTIVE | SHIPPED").unwrap();
        let note = "- ACTIVE build it\n- SHIPPED sent it\n";
        assert_eq!(
            render(note, day(2026, 9, 14), &todo).unwrap(),
            "- ACTIVE build it"
        );
    }

    #[test]
    fn a_date_in_the_future_sinks_to_the_end_of_its_group() {
        let note = "\
## home

- [ ] pay rent >2026-10-01
- [ ] take the bins out
- [ ] book the mot >2026-09-20
- [ ] call the plumber
";
        assert_eq!(
            carry(note),
            "\
## home

- [ ] take the bins out
- [ ] call the plumber
- [ ] pay rent >2026-10-01
- [ ] book the mot >2026-09-20"
        );
    }

    #[test]
    fn a_finished_repeat_comes_back_on_its_next_date() {
        assert_eq!(
            carry("- [x] pay rent >2026-09-01 +1m\n"),
            "- [ ] pay rent >2026-10-01 +1m"
        );
        assert_eq!(
            carry("- [x] water the plants >2026-08-01 +3d\n"),
            "- [ ] water the plants >2026-09-15 +3d"
        );
    }

    #[test]
    fn a_daily_habit_finished_today_is_due_again_tomorrow() {
        assert_eq!(
            render(
                "- [x] read for an hour >2026-09-13 +1d\n",
                day(2026, 9, 14),
                &Todo::default(),
            )
            .unwrap(),
            "- [ ] read for an hour >2026-09-14 +1d"
        );
    }

    #[test]
    fn finishing_a_repeat_early_still_schedules_the_next_one() {
        assert_eq!(
            carry("- [x] pay rent >2026-10-01 +1m\n"),
            "- [ ] pay rent >2026-11-01 +1m"
        );
    }

    #[test]
    fn an_unfinished_repeat_stays_overdue_rather_than_skipping_ahead() {
        assert_eq!(
            carry("- [ ] pay rent >2026-09-01 +1m\n"),
            "- [ ] pay rent >2026-09-01 +1m"
        );
    }

    #[test]
    fn an_open_child_of_a_done_parent_comes_across_on_its_own() {
        let note = "\
- [x] ship it
    - [ ] the deep one
        - why it is not done
- back at the top
";
        assert_eq!(carry(note), "- [ ] the deep one\n    - why it is not done");
    }

    #[test]
    fn a_carried_parent_brings_its_children_rather_than_repeating_them() {
        let note = "- [ ] the parent\n  - [ ] the child\n- after\n";
        assert_eq!(carry(note), "- [ ] the parent\n  - [ ] the child");
    }

    #[test]
    fn a_fenced_block_under_an_item_comes_with_it() {
        let note = "\
- [ ] fix the parser
  - [x] write the failing test
  - it dies here:

    ```rust
    let x = 1;
    ```
- unrelated
";
        assert_eq!(
            carry(note),
            "\
- [ ] fix the parser
  - [x] write the failing test
  - it dies here:

    ```rust
    let x = 1;
    ```"
        );
    }

    #[test]
    fn prose_alone_carries_nothing() {
        assert_eq!(carry("just words\n\nand more words\n"), "");
        assert_eq!(carry("- [ ] one\n\n\n"), "- [ ] one");
    }
}
