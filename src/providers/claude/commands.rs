use super::{Map, Scan, SessionKey, Timestamp, Value, non_empty_str};
use crate::launch::{Command, Launches};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Commands {
    calls: HashMap<String, Command>,
    background: HashMap<String, Option<String>>,
    completed: HashMap<String, (String, Timestamp)>,
}

impl Commands {
    pub(super) fn record(&mut self, owner: &SessionKey, line: &Map<String, Value>, at: Timestamp) {
        let Some(content) = line.get("message").and_then(|msg| msg.get("content")) else {
            return;
        };
        match line.get("type").and_then(Value::as_str) {
            Some("assistant") => {
                for use_ in content.as_array().into_iter().flatten() {
                    if use_["type"] != "tool_use" || use_["name"] != "Bash" {
                        continue;
                    }
                    let Some(id) = non_empty_str(use_.get("id")) else {
                        continue;
                    };
                    let Some(folder) = non_empty_str(line.get("cwd")) else {
                        continue;
                    };
                    let Some(text) = non_empty_str(use_["input"].get("command")) else {
                        continue;
                    };
                    if use_["input"]["run_in_background"] == true {
                        self.background.insert(id.into(), None);
                    }
                    self.calls.insert(
                        id.into(),
                        Command {
                            owner: owner.clone(),
                            started: at,
                            ended: None,
                            folder: folder.into(),
                            text: text.into(),
                        },
                    );
                }
            }
            Some("user") => {
                if let Some(note) = content.as_str() {
                    self.notification(note, at);
                }
                for result in content.as_array().into_iter().flatten() {
                    if result["type"] != "tool_result" {
                        continue;
                    }
                    let Some(id) = non_empty_str(result.get("tool_use_id")) else {
                        continue;
                    };
                    let Some(command) = self.calls.get_mut(id) else {
                        continue;
                    };
                    let outcome = line.get("toolUseResult").unwrap_or(&Value::Null);
                    if result["is_error"] == true && !executed(result, outcome) {
                        continue;
                    }
                    match outcome.get("backgroundTaskId") {
                        Some(Value::String(job)) if !job.is_empty() => {
                            self.background.insert(id.into(), Some(job.clone()));
                        }
                        None if !self.background.contains_key(id) => command.ended = Some(at),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn notification(&mut self, text: &str, at: Timestamp) {
        let Some(body) = text
            .trim()
            .strip_prefix("<task-notification>")
            .and_then(|s| s.strip_suffix("</task-notification>"))
        else {
            return;
        };
        let field = |name: &str| {
            body.split_once(&format!("<{name}>"))?
                .1
                .split_once(&format!("</{name}>"))
                .map(|(value, _)| value)
        };
        if matches!(field("status"), Some("completed" | "failed" | "stopped"))
            && let (Some(id), Some(job)) = (field("tool-use-id"), field("task-id"))
        {
            self.completed.insert(id.into(), (job.into(), at));
        }
    }

    /// A background completion can appear in the parent's transcript.
    pub(super) fn merge(&mut self, other: Self) {
        self.calls.extend(other.calls);
        self.background.extend(other.background);
        self.completed.extend(other.completed);
    }

    pub(super) fn finish(self, root: SessionKey, launches: &mut Launches, scan: Scan) {
        for (id, mut call) in self.calls {
            if scan.cancelled() {
                break;
            }
            if let Some(job) = self.background.get(&id) {
                call.ended = self
                    .completed
                    .get(&id)
                    .filter(|(task, _)| Some(task) == job.as_ref())
                    .map(|(_, at)| *at);
            }
            call.owner = root.clone();
            launches.command(call);
        }
    }
}

// Denied requests also receive a tool result. A nonzero exit still means the
// command ran, as do captured streams or a recorded background task.
fn executed(result: &Value, outcome: &Value) -> bool {
    outcome["exitCode"].is_i64()
        || ["stdout", "stderr", "backgroundTaskId"]
            .iter()
            .any(|field| non_empty_str(outcome.get(*field)).is_some())
        || result["content"].as_str().is_some_and(|text| {
            text.strip_prefix("Exit code ")
                .and_then(|rest| rest.split_whitespace().next())
                .is_some_and(|code| code.parse::<i32>().is_ok())
        })
}
