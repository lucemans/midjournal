use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Where the journal lives and how a day is shaped.
///
/// The nixos module writes `/etc/midjournal.conf`. A file under the user's
/// config directory wins over it, so a value can change without a rebuild.
#[derive(Debug, Clone)]
pub struct Config {
    pub directory: PathBuf,
    pub rollover_hour: i8,
    pub template: Option<PathBuf>,
    pub github_token_file: Option<PathBuf>,
    pub source: Option<PathBuf>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    directory: Option<PathBuf>,
    rollover_hour: Option<i8>,
    template: Option<PathBuf>,
    github_token: Option<GithubToken>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct GithubToken {
    file: Option<PathBuf>,
}

pub const DEFAULT_ROLLOVER_HOUR: i8 = 4;

impl Config {
    pub fn load() -> Result<Self, String> {
        let mut config = Self {
            directory: default_directory()?,
            rollover_hour: DEFAULT_ROLLOVER_HOUR,
            template: None,
            github_token_file: None,
            source: None,
        };

        if let Some(path) = candidates().into_iter().find(|path| path.is_file()) {
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            let file: File = toml::from_str(&text)
                .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;

            if let Some(directory) = file.directory {
                config.directory = directory;
            }
            if let Some(hour) = file.rollover_hour {
                if !(0..=23).contains(&hour) {
                    return Err(format!(
                        "rollover_hour in {} is {hour}, which is not an hour of the day",
                        path.display()
                    ));
                }
                config.rollover_hour = hour;
            }
            config.template = file.template;
            config.github_token_file = file.github_token.and_then(|github_token| github_token.file);
            config.source = Some(path);
        }

        Ok(config)
    }

    /// The GitHub token, read at the moment it is needed and never stored.
    ///
    /// A secret from sops or from `pass` usually ends in a newline, and a
    /// newline in an Authorization header is a request that fails for a reason
    /// nobody guesses on the first try.
    pub fn github_token(&self) -> Result<String, String> {
        let path = self
            .github_token_file
            .as_deref()
            .ok_or("no github token is configured, so there is nothing to authenticate with")?;

        let token = std::fs::read_to_string(path)
            .map_err(|error| {
                format!(
                    "cannot read the github token at {}: {error}",
                    path.display()
                )
            })?
            .trim()
            .to_string();

        if token.is_empty() {
            return Err(format!("the github token at {} is empty", path.display()));
        }
        Ok(token)
    }

    /// Whether the token is configured and readable, for `info` to report.
    /// The value never leaves `github_token`.
    pub fn github_token_state(&self) -> &'static str {
        match &self.github_token_file {
            None => "not configured",
            Some(_) => match self.github_token() {
                Ok(_) => "configured, readable",
                Err(_) => "configured, cannot be read",
            },
        }
    }

    /// `<directory>/YYYY/MM/DD`.
    pub fn day_directory(&self, date: jiff::civil::Date) -> PathBuf {
        self.directory
            .join(format!("{:04}", date.year()))
            .join(format!("{:02}", date.month()))
            .join(format!("{:02}", date.day()))
    }

    pub fn note_path(&self, date: jiff::civil::Date) -> PathBuf {
        self.day_directory(date).join("note.md")
    }

    pub fn activity_path(&self, date: jiff::civil::Date) -> PathBuf {
        self.day_directory(date).join("activity.jsonl")
    }
}

fn candidates() -> Vec<PathBuf> {
    if let Some(explicit) = std::env::var_os("MIDJOURNAL_CONFIG") {
        return vec![PathBuf::from(explicit)];
    }

    let mut paths = Vec::new();
    if let Some(dir) = config_home() {
        paths.push(dir.join("midjournal").join("midjournal.conf"));
    }
    paths.push(PathBuf::from("/etc/midjournal.conf"));
    paths
}

fn config_home() -> Option<PathBuf> {
    match std::env::var_os("XDG_CONFIG_HOME") {
        Some(value) if !value.is_empty() => Some(PathBuf::from(value)),
        _ => home().map(|home| home.join(".config")),
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn default_directory() -> Result<PathBuf, String> {
    home()
        .map(|home| home.join(".midjournal"))
        .ok_or_else(|| "HOME is unset, so there is no default journal directory".to_string())
}

pub fn display(path: &Path) -> String {
    path.display().to_string()
}
