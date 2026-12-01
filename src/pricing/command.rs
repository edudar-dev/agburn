use crate::metadata::Agent;
use std::ffi::OsString;
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub struct PricingCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
}

/// Configure `session --json` without reading the environment or launching a process.
///
/// An explicit override uses Python POSIX shlex syntax with comments disabled; no
/// shell expansion occurs. Without an override, `agburn_executable` must be an
/// absolute executable path with a parent, used to locate the sibling native helper.
/// Invalid paths, empty commands, malformed quoting and NUL return actionable errors.
pub fn session_command(
    override_value: Option<&str>,
    agburn_executable: &Path,
) -> Result<PricingCommand, String> {
    let mut words = match override_value {
        Some(value) => split_override(value)?,
        None => {
            if agburn_executable
                .as_os_str()
                .as_encoded_bytes()
                .contains(&0)
            {
                return Err(
                    "agburn executable path contains NUL; set AGBURN_CCUSAGE to a valid command"
                        .to_owned(),
                );
            }
            if !agburn_executable.is_absolute() || agburn_executable.file_name().is_none() {
                return Err(
                    "provide an absolute executable path to locate ccusage, or set AGBURN_CCUSAGE"
                        .to_owned(),
                );
            }
            let helper = if cfg!(windows) {
                "ccusage.exe"
            } else {
                "ccusage"
            };
            vec![agburn_executable.with_file_name(helper).into_os_string()]
        }
    };
    if words.first().is_none_or(|word| word.is_empty()) {
        return Err("AGBURN_CCUSAGE must contain a nonempty program".to_owned());
    }
    let program = words.remove(0);
    words.extend([OsString::from("session"), OsString::from("--json")]);
    Ok(PricingCommand {
        program,
        args: words,
    })
}

/// Configure `session --json`, appending `--source <agent>` when a single agent is selected.
pub fn session_command_for_agent(
    override_value: Option<&str>,
    agburn_executable: &Path,
    agent: Option<Agent>,
) -> Result<PricingCommand, String> {
    let mut command = session_command(override_value, agburn_executable)?;
    if let Some(selected) = agent {
        let source = match selected {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Antigravity => "antigravity",
        };
        command
            .args
            .extend([OsString::from("--source"), OsString::from(source)]);
    }
    Ok(command)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    Unquoted,
    Single,
    Double,
}

fn split_override(value: &str) -> Result<Vec<OsString>, String> {
    if value.contains('\0') {
        return Err("AGBURN_CCUSAGE program and arguments must not contain NUL".to_owned());
    }
    let mut words = Vec::new();
    let mut word = String::new();
    let mut has_word = false;
    let mut quote = Quote::Unquoted;
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        match (quote, character) {
            (Quote::Unquoted, ' ' | '\t' | '\r' | '\n') => {
                if has_word {
                    words.push(OsString::from(std::mem::take(&mut word)));
                    has_word = false;
                }
            }
            (Quote::Unquoted, '\'') => {
                has_word = true;
                quote = Quote::Single;
            }
            (Quote::Unquoted, '"') => {
                has_word = true;
                quote = Quote::Double;
            }
            (Quote::Single, '\'') | (Quote::Double, '"') => quote = Quote::Unquoted,
            (Quote::Unquoted | Quote::Double, '\\') => {
                let escaped = characters.next().ok_or_else(|| {
                    "AGBURN_CCUSAGE has a trailing escape; complete or quote it".to_owned()
                })?;
                // Python shlex retains backslashes in double quotes except before
                // another backslash or double quote, including before $ and newline.
                if quote == Quote::Double && !matches!(escaped, '\\' | '"') {
                    word.push('\\');
                }
                word.push(escaped);
                has_word = true;
            }
            _ => {
                word.push(character);
                has_word = true;
            }
        }
    }
    if quote != Quote::Unquoted {
        return Err("AGBURN_CCUSAGE has an unmatched quote; close the quote".to_owned());
    }
    if has_word {
        words.push(OsString::from(word));
    }
    Ok(words)
}
