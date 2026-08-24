/// An unchecked item takes with it every following line that is blank or
/// indented further than the item, up to the first line that is neither.
///
/// Blocks come back dedented by the item's own indentation, so an item that
/// sat three levels deep yesterday arrives at the left margin today.
pub fn blocks(note: &str) -> Vec<String> {
    let lines: Vec<&str> = note.lines().collect();
    let mut blocks = Vec::new();
    let mut index = 0;

    while index < lines.len() {
        let Some(indent) = unchecked_item(lines[index]) else {
            index += 1;
            continue;
        };

        let mut end = index + 1;
        while end < lines.len() {
            let line = lines[end];
            if line.trim().is_empty() || indentation(line) > indent {
                end += 1;
            } else {
                break;
            }
        }

        // A trailing blank line belongs to the file rather than to the item.
        let mut last = end;
        while last > index + 1 && lines[last - 1].trim().is_empty() {
            last -= 1;
        }

        blocks.push(
            lines[index..last]
                .iter()
                .map(|line| dedent(line, indent))
                .collect::<Vec<_>>()
                .join("\n"),
        );

        // A nested unchecked item is carried inside its parent, once.
        index = end;
    }

    blocks
}

pub fn render(note: &str) -> String {
    blocks(note).join("\n")
}

/// The indentation of an unchecked item, or `None` for any other line.
fn unchecked_item(line: &str) -> Option<usize> {
    let indent = indentation(line);
    let rest = &line[indent..];
    let rest = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "))?;
    rest.starts_with("[ ]").then_some(indent)
}

/// Counted in characters. A block that mixes tabs and spaces at one visual
/// depth is not supported, and nothing this program writes produces one.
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

    #[test]
    fn takes_the_indented_children_and_leaves_the_rest() {
        let note = "\
## open-lavatory

- [x] land the reconnect fix
- [ ] write the retry test
  - blocked on [open-lavatory#15](gh:v3xlabs/open-lavatory#15)
  - ask peter which fixture to use
- notes from the call went here
";
        assert_eq!(
            render(note),
            "\
- [ ] write the retry test
  - blocked on [open-lavatory#15](gh:v3xlabs/open-lavatory#15)
  - ask peter which fixture to use"
        );
    }

    #[test]
    fn dedents_a_block_to_the_left_margin() {
        let note = "\
- [x] ship it
    - [ ] the deep one
        - why it is not done
- back at the top
";
        assert_eq!(
            render(note),
            "\
- [ ] the deep one
    - why it is not done"
        );
    }

    #[test]
    fn carries_a_nested_unchecked_item_once() {
        let note = "\
- [ ] the parent
  - [ ] the child
- after
";
        assert_eq!(
            blocks(note),
            vec!["- [ ] the parent\n  - [ ] the child".to_string()]
        );
    }

    #[test]
    fn keeps_a_checked_child_and_a_fenced_block() {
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
            render(note),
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
    fn drops_trailing_blank_lines_and_finds_nothing_in_prose() {
        assert_eq!(
            blocks("just words\n\nand more words\n"),
            Vec::<String>::new()
        );
        assert_eq!(render("- [ ] one\n\n\n"), "- [ ] one");
    }
}
