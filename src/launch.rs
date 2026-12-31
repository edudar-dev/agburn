use crate::metadata::SessionKey;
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
    commands: Vec<Command>,
    starts: HashMap<SessionKey, Option<(Timestamp, PathBuf)>>,
}

impl Launches {
    pub fn new(home: PathBuf, temporary: PathBuf) -> Self {
        Self {
            home,
            temporary,
            commands: Vec::new(),
            starts: HashMap::new(),
        }
    }

    pub fn command(&mut self, command: Command) {
        if valid(&command.folder) && !command.text.trim().is_empty() {
            self.commands.push(command);
        }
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

    /// Resolve a unique closest match, ignoring self-links.
    pub fn launcher(&self, key: &SessionKey) -> Option<&SessionKey> {
        let (at, folder) = self.starts.get(key)?.as_ref()?;
        let mut best = 0;
        let mut owner = None;
        for cmd in &self.commands {
            if cmd.owner == *key || cmd.started > *at || cmd.ended.is_none_or(|end| end < *at) {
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
    let Some(path) = folder.to_str() else {
        return false;
    };
    text.match_indices(path).any(|(index, _)| {
        let before = text[..index].chars().next_back();
        let after = text[index + path.len()..]
            .trim_start_matches('/')
            .chars()
            .next();
        let boundary = |c: char| c.is_whitespace() || "'\";&|()<>".contains(c);
        before.is_none_or(|c| boundary(c) || c == '=') && after.is_none_or(boundary)
    })
}
