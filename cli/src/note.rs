use std::path::Path;

const HEADING: &str = "## activity";

pub fn append_tokens(path: &Path, targets: &[(String, String)]) -> Result<(), String> {
    if targets.is_empty() {
        return Ok(());
    }

    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let updated = with_tokens(&text, targets);
    replace(path, &updated)
}

fn with_tokens(text: &str, targets: &[(String, String)]) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let rendered: Vec<String> = targets
        .iter()
        .map(|(target, kind)| format!("- {}", crate::token::render(target, kind)))
        .collect();

    let Some(heading) = lines.iter().position(|line| line.trim_end() == HEADING) else {
        let mut out = text.trim_end().to_string();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(HEADING);
        out.push_str("\n\n");
        out.push_str(&rendered.join("\n"));
        out.push('\n');
        return out;
    };

    let end = lines[heading + 1..]
        .iter()
        .position(|line| is_heading(line))
        .map_or(lines.len(), |offset| heading + 1 + offset);

    let mut insert = end;
    while insert > heading + 1 && lines[insert - 1].trim().is_empty() {
        insert -= 1;
    }

    let mut out: Vec<String> = lines[..insert]
        .iter()
        .map(|line| (*line).to_string())
        .collect();
    if insert == heading + 1 {
        out.push(String::new());
    }
    out.extend(rendered);
    out.extend(lines[insert..].iter().map(|line| (*line).to_string()));

    let mut joined = out.join("\n");
    joined.push('\n');
    joined
}

fn is_heading(line: &str) -> bool {
    let level = line.len() - line.trim_start_matches('#').len();
    (1..=6).contains(&level) && line[level..].starts_with(' ')
}

fn replace(path: &Path, contents: &str) -> Result<(), String> {
    let temporary = path.with_extension("md.midjournal");
    std::fs::write(&temporary, contents)
        .map_err(|error| format!("cannot write {}: {error}", temporary.display()))?;
    std::fs::rename(&temporary, path)
        .map_err(|error| format!("cannot replace {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets() -> Vec<(String, String)> {
        vec![("gh:acme/widget#15".to_string(), "pr".to_string())]
    }

    #[test]
    fn creates_the_heading_when_the_note_has_none() {
        let note = "---\ndate: 2026-08-21\n---\n\n- wrote some prose\n";
        assert_eq!(
            with_tokens(note, &targets()),
            "---\ndate: 2026-08-21\n---\n\n- wrote some prose\n\n## activity\n\n- [widget#15](https://github.com/acme/widget/pull/15)\n"
        );
    }

    #[test]
    fn appends_to_the_section_wherever_the_heading_sits() {
        let note = "\
## activity

- [tool#2210](gh:acme/tool#2210)

## notes

- moved that one up here
";
        assert_eq!(
            with_tokens(note, &targets()),
            "\
## activity

- [tool#2210](gh:acme/tool#2210)
- [widget#15](https://github.com/acme/widget/pull/15)

## notes

- moved that one up here
"
        );
    }

    #[test]
    fn fills_an_empty_section() {
        let note = "# friday\n\n## activity\n";
        assert_eq!(
            with_tokens(note, &targets()),
            "# friday\n\n## activity\n\n- [widget#15](https://github.com/acme/widget/pull/15)\n"
        );
    }

    #[test]
    fn a_subsection_ends_the_section() {
        let note = "## activity\n\n- [a#1](gh:o/a#1)\n\n### yesterday\n\n- [b#2](gh:o/b#2)\n";
        assert_eq!(
            with_tokens(note, &targets()),
            "## activity\n\n- [a#1](gh:o/a#1)\n- [widget#15](https://github.com/acme/widget/pull/15)\n\n### yesterday\n\n- [b#2](gh:o/b#2)\n"
        );
    }
}
