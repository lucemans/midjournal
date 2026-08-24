use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// One line of a day's `activity.jsonl`.
///
/// A reader ignores a field it does not know, which is what lets a later
/// source add one without every other runtime being rebuilt first. Serde does
/// that by default and this struct must not be told otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub kind: String,
    pub at: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<String>,
    /// Which branch a commit was pushed to. Absent for everything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

pub fn read_day(path: &Path) -> Result<Vec<Record>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };

    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str(line)
                .map_err(|error| format!("{}:{}: {error}", path.display(), index + 1))
        })
        .collect()
}

/// Append records, and report which ids the file had never seen.
///
/// The caller offers a token for exactly those ids, which is the whole of the
/// offered once rule: the ledger is the file, and nothing else records it.
pub fn append(path: &Path, records: &[Record]) -> Result<Vec<String>, String> {
    if records.is_empty() {
        return Ok(Vec::new());
    }

    let mut seen: Vec<String> = read_day(path)?
        .into_iter()
        .map(|record| record.id)
        .collect();

    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?;

    let mut fresh = Vec::new();
    for record in records {
        // One record, one write. A line built in pieces can interleave with
        // another writer and leave two halves that no reader can parse.
        let mut line = serde_json::to_string(record)
            .map_err(|error| format!("cannot serialise a record: {error}"))?;
        line.push('\n');
        file.write_all(line.as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;

        if !seen.contains(&record.id) {
            seen.push(record.id.clone());
            fresh.push(record.id.clone());
        }
    }

    Ok(fresh)
}

/// The last record in a file carrying this id. A later line supersedes an
/// earlier one, so the last one is the current state.
pub fn latest(records: Vec<Record>, id: &str) -> Option<Record> {
    records.into_iter().rfind(|record| record.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, at: &str, events: &[&str]) -> Record {
        Record {
            id: id.to_string(),
            kind: "pr".to_string(),
            at: at.to_string(),
            title: "fix reconnect backoff".to_string(),
            events: events.iter().map(|event| (*event).to_string()).collect(),
            branch: None,
        }
    }

    #[test]
    fn an_unknown_field_is_ignored_rather_than_fatal() {
        let line = r#"{"id":"gh:a/b#1","kind":"pr","at":"2026-08-21T14:02:11Z","title":"t","mood":"good"}"#;
        let parsed: Record = serde_json::from_str(line).unwrap();
        assert_eq!(parsed.id, "gh:a/b#1");
        assert!(parsed.events.is_empty());
    }

    #[test]
    fn an_empty_events_list_is_not_written() {
        let line = serde_json::to_string(&record("gh:a/b#1", "2026-08-21T14:02:11Z", &[])).unwrap();
        assert!(!line.contains("events"));
    }

    #[test]
    fn the_last_line_wins() {
        let records = vec![
            record("gh:a/b#1", "2026-08-21T14:02:11Z", &["opened"]),
            record("gh:a/b#2", "2026-08-21T15:00:00Z", &["opened"]),
            record("gh:a/b#1", "2026-08-21T17:55:40Z", &["opened", "merged"]),
        ];
        let current = latest(records, "gh:a/b#1").unwrap();
        assert_eq!(current.events, vec!["opened", "merged"]);
    }

    #[test]
    fn an_id_is_fresh_once_and_never_again() {
        let directory = std::env::temp_dir().join(format!("midjournal-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("activity.jsonl");
        let _ = std::fs::remove_file(&path);

        let morning = append(
            &path,
            &[
                record("gh:a/b#1", "2026-08-21T14:02:11Z", &["opened"]),
                record("gh:a/b#2", "2026-08-21T15:00:00Z", &["opened"]),
            ],
        )
        .unwrap();
        assert_eq!(morning, vec!["gh:a/b#1", "gh:a/b#2"]);

        let evening = append(
            &path,
            &[
                record("gh:a/b#1", "2026-08-21T17:55:40Z", &["opened", "merged"]),
                record("gh:a/b#3", "2026-08-21T18:00:00Z", &["opened"]),
            ],
        )
        .unwrap();
        assert_eq!(evening, vec!["gh:a/b#3"]);
        assert_eq!(read_day(&path).unwrap().len(), 4);

        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn a_missing_file_reads_as_no_records() {
        assert!(read_day(Path::new("/nonexistent/activity.jsonl"))
            .unwrap()
            .is_empty());
    }
}
