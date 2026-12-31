//! The rules file a plan or a shift has of its own, beside its contract: the settings it chose, what it
//! took from the catalogs, and who works it.

use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::line_ends::without_mark;
use nightshift_domain::own_parts::TEAM_RULE;
use serde_json::{Map, Value};

use crate::project::state_dir::is_plain_file;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::write;

/// The name of that file.
pub(crate) const FILE: &str = "rules.json";

/// The rules file beside the contract at `contract`, whether or not it is there.
#[must_use]
pub fn beside(contract: &Path) -> PathBuf {
    contract.with_file_name(FILE)
}

/// What the rules file at `file` holds; empty when there is none.
///
/// # Errors
/// The file is there but is not a JSON object, in words that name it.
pub fn read_rules(file: &Path) -> Result<Map<String, Value>, String> {
    if !file.is_named() {
        return Ok(Map::new());
    }
    if !is_plain_file(file) {
        return Err(format!("{} is not a plain file", file.display()));
    }
    let text = fs::read_to_string(file)
        .map_err(|e| format!("{} could not be read: {e}", file.display()))?;
    match serde_json::from_str::<Value>(without_mark(&text)) {
        Ok(Value::Object(rules)) => Ok(rules),
        Ok(_) => Err(format!("{} is not a JSON object", file.display())),
        Err(e) => Err(format!("{} is not JSON: {e}", file.display())),
    }
}

/// Writes `rules` to `file`, or takes the file away when they hold nothing.
///
/// # Errors
/// The file could not be written or removed.
pub fn write_rules(file: &Path, rules: &Map<String, Value>) -> io::Result<()> {
    if rules.is_empty() {
        return match fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    write::replace(
        file,
        &(nightshift_domain::json::pretty(&Value::Object(rules.clone())) + "\n"),
    )
}

/// Who works the list that has its rules at `file`, each line by its name; `None` when they do not
/// say.
///
/// # Errors
/// The file is there and cannot be read, or says it in another shape, in words that name it.
pub fn team(file: &Path) -> Result<Option<Vec<(String, String)>>, String> {
    let rules = read_rules(file)?;
    let Some(said) = rules.get(TEAM_RULE) else {
        return Ok(None);
    };
    said.as_object()
        .and_then(|lines| {
            lines
                .iter()
                .map(|(name, words)| Some((name.clone(), words.as_str()?.to_owned())))
                .collect()
        })
        .map(Some)
        .ok_or_else(|| {
            format!(
                "{}: {TEAM_RULE} is not an object of lines, each a name and its words",
                file.display()
            )
        })
}

/// Give the rules at `file` the lines `team` about who works the list. Every other rule stays.
///
/// # Errors
/// The file cannot be read as rules, or cannot be written.
pub fn set_team(file: &Path, team: &[(String, String)]) -> io::Result<()> {
    let mut rules =
        read_rules(file).map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why))?;
    let was = rules.clone();
    if team.is_empty() {
        rules.remove(TEAM_RULE);
    } else {
        let lines = team
            .iter()
            .map(|(name, words)| (name.clone(), Value::String(words.clone())))
            .collect();
        rules.insert(TEAM_RULE.to_owned(), Value::Object(lines));
    }
    if rules == was {
        return Ok(());
    }
    write_rules(file, &rules)
}
