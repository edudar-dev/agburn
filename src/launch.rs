use crate::metadata::{Agent, SessionKey};
use crate::timestamps::Timestamp;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

/// A command belongs to its top-level session. Only a recorded completion bounds its interval.
#[derive(Debug)]
pub struct Command {
    pub owner: SessionKey,
    pub started: Timestamp,
    pub ended: Option<Timestamp>,
    pub folder: PathBuf,
    pub text: String,
}

/// Eligible session starts and commands collected for this refresh.
#[derive(Debug)]
pub struct Launches {
    home: PathBuf,
    temporary: PathBuf,
    commands: Vec<(Command, Option<Agent>)>,
    checks: HashMap<SessionKey, fn(&str) -> bool>,
    starts: HashMap<SessionKey, Option<(Timestamp, PathBuf)>>,
}

impl Launches {
    pub(crate) fn merge_agent(&mut self, other: Self) {
        self.commands.extend(other.commands);
        self.checks.extend(other.checks);
        self.starts.extend(other.starts);
    }

    pub fn new(home: PathBuf, temporary: PathBuf) -> Self {
        Self {
            home,
            temporary,
            commands: Vec::new(),
            checks: HashMap::new(),
            starts: HashMap::new(),
        }
    }

    pub fn command(&mut self, command: Command) {
        self.record(command, None);
    }

    pub(crate) fn command_for(&mut self, command: Command, target: crate::metadata::Agent) {
        self.record(command, Some(target));
    }

    fn record(&mut self, command: Command, target: Option<crate::metadata::Agent>) {
        if valid(&command.folder) && !command.text.trim().is_empty() {
            self.commands.push((command, target));
        }
    }

    /// Some entry points also represent interactive sessions. Their provider
    /// supplies an invocation check for commands without a known target.
    pub(crate) fn require_invocation(&mut self, key: SessionKey, check: fn(&str) -> bool) {
        self.checks.insert(key, check);
    }

    /// Conflicting copies of a session cannot establish a unique start.
    pub fn start(&mut self, key: SessionKey, at: Timestamp, folder: PathBuf) {
        if !valid(&folder) {
            return;
        }
        let start = Some((at, folder));
        self.starts
            .entry(key)
            .and_modify(|old| {
                if *old != start {
                    *old = None;
                }
            })
            .or_insert(start);
    }

    /// A worker's own start never receives a launcher, even if discovered
    /// before the provider resolved the worker's native or external parent.
    pub(crate) fn exclude(&mut self, key: &SessionKey) {
        self.starts.remove(key);
    }

    /// Resolve a unique closest match, ignoring self-links.
    pub fn launcher(&self, key: &SessionKey) -> Option<&SessionKey> {
        let (at, folder) = self.starts.get(key)?.as_ref()?;
        let mut best = 0;
        let mut owner = None;
        for (cmd, target) in &self.commands {
            if target.is_some_and(|agent| agent != key.agent) {
                continue;
            }
            if cmd.owner == *key || cmd.started > *at || cmd.ended.is_none_or(|end| end < *at) {
                continue;
            }
            if target.is_none() && self.checks.get(key).is_some_and(|check| !check(&cmd.text)) {
                continue;
            }
            let Some(depth) = folder
                .ancestors()
                .find(|path| self.specific(path) && (cmd.folder == *path || names(&cmd.text, path)))
                .map(|path| path.components().count())
            else {
                continue;
            };
            if depth > best {
                best = depth;
                owner = Some(&cmd.owner);
            } else if depth == best && owner != Some(&cmd.owner) {
                owner = None;
            }
        }
        owner
    }

    fn specific(&self, folder: &Path) -> bool {
        folder.parent().is_some()
            && !self.home.starts_with(folder)
            && !self.temporary.starts_with(folder)
            && !["/tmp", "/private/tmp", "/var/tmp", "/private/var/tmp"]
                .iter()
                .any(|root| Path::new(root).starts_with(folder))
    }
}

fn valid(folder: &Path) -> bool {
    folder.is_absolute() && !folder.components().any(|part| part == Component::ParentDir)
}

/// Match complete path arguments, never a substring of another folder or a filename.
fn names(text: &str, folder: &Path) -> bool {
    let matches = |word: &str| {
        Path::new(word) == folder
            || word
                .split_once('=')
                .is_some_and(|(_, value)| Path::new(value) == folder)
    };
    let mut quote = None;
    let mut word = String::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if Some(ch) == quote {
            quote = None;
        } else if ch == '\\' && quote != Some('\'') {
            let Some(next) = chars.next() else {
                return false;
            };
            if quote == Some('"') && !"\"\\$`".contains(next) {
                word.push(ch);
            }
            word.push(next);
        } else if quote.is_some() {
            word.push(ch);
        } else if matches!(ch, '\'' | '"') {
            quote = Some(ch);
        } else if ch.is_whitespace() || ";&|()<>".contains(ch) {
            if matches(&word) {
                return true;
            }
            word.clear();
        } else {
            word.push(ch);
        }
    }
    quote.is_none() && matches(&word)
}
