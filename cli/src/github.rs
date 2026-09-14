use serde::Deserialize;

use crate::config::Config;
use crate::record::Record;

const API: &str = "https://api.github.com";
const AGENT: &str = concat!("midjournal/", env!("CARGO_PKG_VERSION"));

pub struct Fetched {
    pub records: Vec<Record>,
    pub unreadable: Vec<(String, String)>,
}

/// Where a request has got to, on stderr, and only when somebody is watching.
/// A run whose stderr is captured stays quiet, because the plugin reads that
/// stream to find out what went wrong and progress is not a failure.
fn step(saying: &str) {
    use std::io::IsTerminal;
    if std::io::stderr().is_terminal() {
        eprintln!("  {saying}");
    }
}

pub fn fetch(
    config: &Config,
    from: jiff::Timestamp,
    to: jiff::Timestamp,
) -> Result<Fetched, String> {
    step("reading the token");
    let token = config.github_token()?;
    let login = viewer(&token)?;
    step(&format!("asking github for {login}"));

    // A `+` is the space between two search terms, because a url query holds
    // it that way and nothing here escapes anything: ureq escapes the `%` of
    // an escape, and a query that arrives pre-escaped is a query github
    // refuses. For the same reason the window ends in `Z` rather than the
    // `+00:00` the search documentation writes, which would read as a space.
    let window = format!("{from}..{to}");

    let mut records = Vec::new();
    let mut unreadable: Vec<(String, String)> = Vec::new();

    // Each is asked twice, once per kind, because the search refuses a query
    // that does not say which of the two it wants.
    for kind in ["is:pull-request", "is:issue"] {
        step(&format!("{} you opened or closed", &kind[3..]));
        for item in issues(&token, &format!("author:{login}+{kind}+created:{window}"))? {
            let at = item.created_at.clone();
            push(&mut records, item.into_record(&at)?);
        }
        for item in issues(&token, &format!("author:{login}+{kind}+closed:{window}"))? {
            let Some(at) = item.merged_or_closed() else {
                continue;
            };
            push(&mut records, item.into_record(&at)?);
        }
    }

    step("your event feed");
    let feed = events(&token, &login, from, to)?;

    for event in &feed {
        if event.kind != "PullRequestReviewEvent" {
            continue;
        }
        let (Some(review), Some(pull_request)) =
            (&event.payload.review, &event.payload.pull_request)
        else {
            continue;
        };

        // The feed's copy of a pull request carries a number and no title, and
        // a title is the source's own words or it is nothing.
        let title = match get::<Title>(&token, &pull_request.url) {
            Ok(pull) => pull.title,
            Err(error) => {
                unreadable.push((
                    format!("{}#{}", event.repo.name, pull_request.number),
                    error,
                ));
                continue;
            }
        };

        push(
            &mut records,
            Record {
                id: format!("gh:{}#{}", event.repo.name, pull_request.number),
                kind: "pr".to_string(),
                at: utc(&review.submitted_at)?,
                title,
                events: vec!["reviewed".to_string()],
                branch: None,
            },
        );
    }

    // The feed is not in time order, so a delete carries the moment it
    // happened. A branch pushed to after it was deleted is a branch that
    // exists, which is what renaming a default branch looks like from here.
    let mut deleted: Vec<(String, String, jiff::Timestamp)> = Vec::new();
    for event in &feed {
        if event.kind != "DeleteEvent" || event.payload.ref_type.as_deref() != Some("branch") {
            continue;
        }
        let (Some(git_ref), Ok(at)) = (
            &event.payload.git_ref,
            event.created_at.parse::<jiff::Timestamp>(),
        ) else {
            continue;
        };
        deleted.push((event.repo.name.clone(), git_ref.clone(), at));
    }

    let mut branches: Vec<(String, String)> = Vec::new();
    for event in &feed {
        if event.kind != "PushEvent" {
            continue;
        }
        let (Some(git_ref), Ok(at)) = (
            &event.payload.git_ref,
            event.created_at.parse::<jiff::Timestamp>(),
        ) else {
            continue;
        };
        let pair = (
            event.repo.name.clone(),
            git_ref.trim_start_matches("refs/heads/").to_string(),
        );
        let gone = deleted.iter().any(|(repository, branch, deleted_at)| {
            *repository == pair.0 && *branch == pair.1 && *deleted_at > at
        });
        if !branches.contains(&pair) && !gone {
            branches.push(pair);
        }
    }

    step("commits you authored");
    let found: CommitSearch = get(
        &token,
        &format!("{API}/search/commits?q=author:{login}+committer-date:{window}&per_page=100"),
    )?;

    let mut defaults: Vec<(String, String)> = Vec::new();
    for hit in found.items {
        let repository = hit.repository.full_name;

        let known = defaults
            .iter()
            .find(|(named, _)| *named == repository)
            .cloned();
        let branch = match known {
            Some((_, branch)) => branch,
            None => match get::<Head>(&token, &format!("{API}/repos/{repository}")) {
                Ok(head) => {
                    defaults.push((repository.clone(), head.default_branch.clone()));
                    head.default_branch
                }
                Err(error) => {
                    unreadable.push((repository, error));
                    continue;
                }
            },
        };

        push(
            &mut records,
            commit_record(&repository, &branch, &hit.sha, &hit.commit)?,
        );
    }

    for (repository, branch) in &branches {
        let url = format!(
            "{API}/repos/{repository}/commits\
             ?sha={branch}&author={login}&since={from}&until={to}&per_page=100"
        );
        match get::<Vec<Commit>>(&token, &url) {
            Ok(commits) => {
                for commit in commits {
                    push(
                        &mut records,
                        commit_record(repository, branch, &commit.sha, &commit.commit)?,
                    );
                }
            }
            Err(error) => unreadable.push((format!("{repository} on {branch}"), error)),
        }
    }

    Ok(Fetched {
        records,
        unreadable,
    })
}

fn viewer(token: &str) -> Result<String, String> {
    let user: Viewer = ask(Some(token), &format!("{API}/user"))
        .map_err(|error| format!("the token cannot name its owner: {error}"))?;
    Ok(user.login)
}

fn issues(token: &str, query: &str) -> Result<Vec<Issue>, String> {
    let url = format!("{API}/search/issues?q={query}&per_page=100&advanced_search=true");
    let found: IssueSearch = get(token, &url)?;
    Ok(found.items)
}

/// The events inside the window, from a feed that holds 300 of them.
///
/// The feed is not in time order. It has been seen to answer 17:33, then
/// 15:27, then 20:05, so every page is read and filtered rather than scanned
/// until the window ends.
fn events(
    token: &str,
    login: &str,
    from: jiff::Timestamp,
    to: jiff::Timestamp,
) -> Result<Vec<Event>, String> {
    let mut inside: Vec<Event> = Vec::new();
    let mut answered = false;
    let mut refused = String::new();

    // Both feeds, because each holds what the other does not. With the token
    // attached the feed carries the private repositories it can see and drops
    // the organisations it was not granted: one measured here answered 122
    // events with the token and 298 without. With nothing attached it carries
    // every public event and no private one. Neither alone is the day.
    for attempt in [Some(token), None] {
        for page in 1..=3 {
            let url = format!("{API}/users/{login}/events?per_page=100&page={page}");
            let events: Vec<Event> = match ask(attempt, &url) {
                Ok(events) => events,
                Err(error) => {
                    refused = error;
                    break;
                }
            };
            answered = true;
            if events.is_empty() {
                break;
            }

            for event in events {
                let Ok(at) = event.created_at.parse::<jiff::Timestamp>() else {
                    continue;
                };
                if at < from || at >= to || inside.iter().any(|seen| seen.id == event.id) {
                    continue;
                }
                inside.push(event);
            }
        }
    }

    if !answered {
        return Err(refused);
    }
    Ok(inside)
}

fn commit_record(
    repository: &str,
    branch: &str,
    sha: &str,
    commit: &CommitBody,
) -> Result<Record, String> {
    Ok(Record {
        id: format!("gh:{repository}@{}", &sha[..7]),
        kind: "commit".to_string(),
        at: utc(&commit.committer.date)?,
        title: commit
            .message
            .lines()
            .next()
            .unwrap_or_default()
            .to_string(),
        events: Vec::new(),
        branch: Some(branch.to_string()),
    })
}

fn push(records: &mut Vec<Record>, record: Record) {
    match records.iter_mut().find(|seen| seen.id == record.id) {
        Some(seen) => {
            for event in record.events {
                if !seen.events.contains(&event) {
                    seen.events.push(event);
                }
            }
            if record.at > seen.at {
                seen.at = record.at;
            }
        }
        None => records.push(record),
    }
}

/// One question, asked with the token and then, if that fails, without it.
///
/// A token subtracts. GitHub answers `403` for a public repository in an
/// organisation a token was not granted, and hides that organisation's events
/// from the feed, so a token scoped to one account is answered less than a
/// stranger is. Asking again with nothing attached is what makes the pull
/// independent of the scope of the token it was given, and it costs one extra
/// request only where the first answer was refused.
fn get<T: serde::de::DeserializeOwned>(token: &str, url: &str) -> Result<T, String> {
    match ask(Some(token), url) {
        Ok(answer) => Ok(answer),
        Err(_) => ask(None, url),
    }
}

fn ask<T: serde::de::DeserializeOwned>(token: Option<&str>, url: &str) -> Result<T, String> {
    let endpoint = url
        .trim_start_matches(API)
        .split('?')
        .next()
        .unwrap_or(url)
        .to_string();

    let mut request = ureq::get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", AGENT);
    if let Some(token) = token {
        request = request.header("Authorization", format!("bearer {token}"));
    }

    let mut response = request
        .call()
        .map_err(|error| format!("{error} at {endpoint}"))?;

    response
        .body_mut()
        .read_json()
        .map_err(|error| format!("cannot read the answer from {endpoint}: {error}"))
}

fn utc(at: &str) -> Result<String, String> {
    at.parse::<jiff::Timestamp>()
        .map(|moment| moment.to_string())
        .map_err(|error| format!("cannot read the time `{at}`: {error}"))
}

#[derive(Deserialize)]
struct Viewer {
    login: String,
}

#[derive(Deserialize)]
struct IssueSearch {
    items: Vec<Issue>,
}

#[derive(Deserialize)]
struct Issue {
    number: u64,
    title: String,
    state: String,
    created_at: String,
    closed_at: Option<String>,
    repository_url: String,
    pull_request: Option<Merge>,
}

#[derive(Deserialize)]
struct Merge {
    merged_at: Option<String>,
}

impl Issue {
    fn merged_or_closed(&self) -> Option<String> {
        self.pull_request
            .as_ref()
            .and_then(|merge| merge.merged_at.clone())
            .or_else(|| self.closed_at.clone())
    }

    fn into_record(self, at: &str) -> Result<Record, String> {
        let repository = self
            .repository_url
            .split_once("/repos/")
            .map(|(_, tail)| tail)
            .ok_or_else(|| format!("cannot read a repository in `{}`", self.repository_url))?;
        let id = format!("gh:{repository}#{}", self.number);

        let merged = self
            .pull_request
            .as_ref()
            .is_some_and(|merge| merge.merged_at.is_some());
        let mut events = vec!["opened".to_string()];
        if merged {
            events.push("merged".to_string());
        } else if self.state == "closed" {
            events.push("closed".to_string());
        }

        Ok(Record {
            id,
            kind: if self.pull_request.is_some() {
                "pr".to_string()
            } else {
                "issue".to_string()
            },
            at: utc(at)?,
            title: self.title,
            events,
            branch: None,
        })
    }
}

#[derive(Deserialize)]
struct Event {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    created_at: String,
    repo: EventRepository,
    payload: Payload,
}

#[derive(Deserialize)]
struct EventRepository {
    name: String,
}

#[derive(Deserialize)]
struct Payload {
    #[serde(rename = "ref")]
    git_ref: Option<String>,
    ref_type: Option<String>,
    review: Option<Review>,
    pull_request: Option<EventPullRequest>,
}

#[derive(Deserialize)]
struct Review {
    submitted_at: String,
}

#[derive(Deserialize)]
struct EventPullRequest {
    number: u64,
    url: String,
}

#[derive(Deserialize)]
struct Title {
    title: String,
}

#[derive(Deserialize)]
struct Commit {
    sha: String,
    commit: CommitBody,
}

#[derive(Deserialize)]
struct CommitBody {
    message: String,
    committer: CommitStamp,
}

#[derive(Deserialize)]
struct CommitStamp {
    date: String,
}

#[derive(Deserialize)]
struct CommitSearch {
    items: Vec<CommitHit>,
}

#[derive(Deserialize)]
struct CommitHit {
    sha: String,
    commit: CommitBody,
    repository: RepositoryName,
}

#[derive(Deserialize)]
struct RepositoryName {
    full_name: String,
}

#[derive(Deserialize)]
struct Head {
    default_branch: String,
}
