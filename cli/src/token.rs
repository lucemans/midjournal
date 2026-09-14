pub fn render(target: &str, kind: &str) -> String {
    let destination = url(target, kind).unwrap_or_else(|| target.to_string());
    format!("[{}]({destination})", label(target))
}

const GITHUB: &str = "https://github.com/";

pub fn url(target: &str, kind: &str) -> Option<String> {
    let rest = target.strip_prefix("gh:")?;

    if let Some((repository, sha)) = rest.split_once('@') {
        return Some(format!("{GITHUB}{repository}/commit/{sha}"));
    }

    let (repository, number) = rest.split_once('#')?;
    let section = if kind == "issue" { "issues" } else { "pull" };
    Some(format!("{GITHUB}{repository}/{section}/{number}"))
}

pub fn from_url(value: &str) -> Option<String> {
    let path = value.strip_prefix(GITHUB)?;
    let mut parts = path.split('/');
    let owner = parts.next()?;
    let name = parts.next()?;
    let section = parts.next()?;
    let last = parts.next()?.split(['?', '#']).next()?;

    if owner.is_empty() || name.is_empty() || last.is_empty() {
        return None;
    }

    match section {
        "commit" | "commits" => Some(format!("gh:{owner}/{name}@{last}")),
        "pull" | "issues" => Some(format!("gh:{owner}/{name}#{last}")),
        _ => None,
    }
}

pub fn label(target: &str) -> String {
    if let Some(rest) = target.strip_prefix("gh:") {
        return github_label(rest).unwrap_or_else(|| target.to_string());
    }
    if let Some(rest) = target.strip_prefix("meet:") {
        return meeting_label(rest).unwrap_or_else(|| target.to_string());
    }
    target.to_string()
}

fn github_label(rest: &str) -> Option<String> {
    let separator = rest.find(['#', '@'])?;
    let (path, suffix) = rest.split_at(separator);
    let repository = path.rsplit('/').next()?;
    (!repository.is_empty()).then(|| format!("{repository}{suffix}"))
}

fn meeting_label(rest: &str) -> Option<String> {
    let identifier = rest.split_once(':').map_or(rest, |(_, tail)| tail);
    let mut parts = identifier.splitn(5, '-');
    let (_year, _month, _day) = (parts.next()?, parts.next()?, parts.next()?);
    let time = parts.next()?;
    let room = parts.next()?;

    if time.len() != 4 || !time.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(format!("{room} {}:{}", &time[..2], &time[2..]))
}

pub struct Found {
    pub target: String,
    pub whole: std::ops::Range<usize>,
    pub label: std::ops::Range<usize>,
}

pub fn scan(line: &str) -> Vec<Found> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'[' => {
                if let Some(token) = markdown_link(line, index) {
                    index = token.whole.end;
                    found.push(token);
                    continue;
                }
            }
            b'@' if index == 0 || bytes[index - 1].is_ascii_whitespace() => {
                let end = line[index + 1..]
                    .find(char::is_whitespace)
                    .map_or(line.len(), |offset| index + 1 + offset);
                let bare = &line[index + 1..end];
                if is_target(bare) {
                    found.push(Found {
                        target: bare.to_string(),
                        whole: index..end,
                        label: index..end,
                    });
                    index = end;
                    continue;
                }
            }
            _ => {}
        }
        index += 1;
    }

    found
}

fn markdown_link(line: &str, open: usize) -> Option<Found> {
    let close = line[open..].find("](")? + open;
    let end = line[close + 2..].find(')')? + close + 2;
    let destination = &line[close + 2..end];

    let target = from_url(destination)
        .or_else(|| is_target(destination).then(|| destination.to_string()))?;

    Some(Found {
        target,
        whole: open..end + 1,
        label: open + 1..close,
    })
}

fn is_target(value: &str) -> bool {
    let Some((source, identifier)) = value.split_once(':') else {
        return false;
    };
    !source.is_empty()
        && !identifier.is_empty()
        && source.bytes().all(|byte| byte.is_ascii_lowercase())
        && !identifier.starts_with("//")
        && !matches!(source, "mailto" | "tel")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_come_from_the_target() {
        assert_eq!(label("gh:acme/widget#15"), "widget#15");
        assert_eq!(label("gh:acme/widget@a3f91c2"), "widget@a3f91c2");
        assert_eq!(label("meet:jitsi:2026-08-21-0930-standup"), "standup 09:30");
    }

    #[test]
    fn an_unknown_shape_labels_itself() {
        assert_eq!(label("gh:no-separator"), "gh:no-separator");
        assert_eq!(label("meet:jitsi:nonsense"), "meet:jitsi:nonsense");
        assert_eq!(label("linear:ENG-42"), "linear:ENG-42");
    }

    #[test]
    fn renders_a_clickable_link() {
        assert_eq!(
            render("gh:acme/widget#15", "pr"),
            "[widget#15](https://github.com/acme/widget/pull/15)"
        );
        assert_eq!(
            render("gh:acme/widget#15", "issue"),
            "[widget#15](https://github.com/acme/widget/issues/15)"
        );
        assert_eq!(
            render("gh:acme/widget@a3f91c2", "commit"),
            "[widget@a3f91c2](https://github.com/acme/widget/commit/a3f91c2)"
        );
        assert_eq!(
            render("meet:jitsi:2026-08-21-0930-standup", "meeting"),
            "[standup 09:30](meet:jitsi:2026-08-21-0930-standup)"
        );
    }

    #[test]
    fn a_url_maps_back_to_the_id_that_made_it() {
        for (target, kind) in [
            ("gh:acme/widget#15", "pr"),
            ("gh:acme/widget#15", "issue"),
            ("gh:acme/widget@a3f91c2", "commit"),
        ] {
            let round_trip = from_url(&url(target, kind).unwrap()).unwrap();
            assert_eq!(round_trip, target);
        }
        assert_eq!(from_url("https://github.com/acme"), None);
        assert_eq!(from_url("https://example.com/a/b/pull/1"), None);
    }

    #[test]
    fn scans_links_and_bare_tokens() {
        let line = "- shipped [widget#15](https://github.com/acme/widget/pull/15) after @gh:acme/tool#2210";
        let found = scan(line);
        assert_eq!(
            found
                .iter()
                .map(|token| token.target.as_str())
                .collect::<Vec<_>>(),
            vec!["gh:acme/widget#15", "gh:acme/tool#2210"]
        );

        assert_eq!(
            &line[found[0].whole.clone()],
            "[widget#15](https://github.com/acme/widget/pull/15)"
        );
        assert_eq!(&line[found[0].label.clone()], "widget#15");

        assert_eq!(&line[found[1].whole.clone()], "@gh:acme/tool#2210");
        assert_eq!(&line[found[1].label.clone()], "@gh:acme/tool#2210");
    }

    #[test]
    fn leaves_ordinary_prose_alone() {
        assert!(scan("- read [the docs](https://example.com) this morning").is_empty());
        assert!(scan("- user@example.com sent a mail").is_empty());
        assert!(scan("- mailed [alice](mailto:alice@example.com) about it").is_empty());
        assert!(scan("- see file:///etc/nixos/flake.nix").is_empty());
        assert!(scan("- nothing here at all").is_empty());
    }
}
