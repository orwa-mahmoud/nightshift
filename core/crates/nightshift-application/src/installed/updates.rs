//! What is published and what is installed: the plugin's newest release, the screens that fit a
//! core, and the hosts whose copy is behind. `runtime/updates.tsv` names where to ask. The answer
//! is kept in the per-user folder, so Doctor reads it without the network.

use crate::host::accounts;
use crate::system::network;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nightshift_domain::screens::Version;
use serde_json::{json, Value};

/// The addresses file, relative to the plugin folder.
const ADDRESSES_FILE: &str = "runtime/updates.tsv";
/// Replaces the index address, for a mirror.
const INDEX_ENV: &str = "NIGHTSHIFT_UPDATES_INDEX";
/// The per-user file that keeps the last answer.
const KEPT_FILE: &str = "updates.json";
/// The tag of a package's newest release.
const LATEST: &str = "latest";
/// How many characters of a contract's digest its tag carries.
const TAG_DIGEST: usize = 16;

const ANSWER_TIME: Duration = Duration::from_secs(10);
/// A package's tags are one short line each.
const ANSWER_LIMIT: usize = 1024 * 1024;

type Tags = BTreeMap<String, String>;

/// The published versions, as last read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    /// When it was read, in UNIX seconds.
    pub at: i64,
    /// The plugin's newest release.
    pub plugin: Option<String>,
    /// The screens' tags, each with the version it names.
    screens: Tags,
}

impl Published {
    fn to_json(&self) -> Value {
        json!({ "at": self.at, "plugin": self.plugin, "screens": self.screens })
    }

    fn from_json(kept: &Value) -> Option<Self> {
        Some(Self {
            at: kept.get("at")?.as_i64()?,
            plugin: kept
                .get("plugin")
                .and_then(Value::as_str)
                .map(str::to_owned),
            screens: tags_of(kept.get("screens")?)?,
        })
    }

    /// The newest screens published for the core contract `contract`.
    #[must_use]
    pub fn screens_for(&self, contract: &str) -> Option<&str> {
        let digest = contract.get(..TAG_DIGEST).unwrap_or(contract);
        self.screens
            .get(&format!("contract-{digest}"))
            .map(String::as_str)
            .filter(|v| Version::parse(v).is_some())
    }
}

/// Whether `version` comes after `than`; text that is no version comes after nothing.
#[must_use]
pub fn newer(version: &str, than: &str) -> bool {
    match (Version::parse(version), Version::parse(than)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// The value of `name` in `file` of the plugin at `root`, a table of tab-separated rows.
pub(crate) fn row(root: &Path, file: &str, name: &str) -> Result<String, String> {
    let path = root.join(file);
    let text = crate::system::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'))
        .find(|(key, value)| *key == name && !value.trim().is_empty())
        .map(|(_, value)| value.trim().to_owned())
        .ok_or_else(|| format!("{} names no {name}", path.display()))
}

/// A package's tags as the registry answers them; `None` for anything else.
fn tags_of(answer: &Value) -> Option<Tags> {
    answer
        .as_object()?
        .iter()
        .map(|(tag, version)| Some((tag.clone(), version.as_str()?.to_owned())))
        .collect()
}

fn tags(index: &str, package: &str) -> Result<Tags, String> {
    let address = index.replace("{package}", package);
    let said = network::fetch(&address, ANSWER_TIME, ANSWER_LIMIT)?;
    serde_json::from_slice(&said)
        .ok()
        .and_then(|answer| tags_of(&answer))
        .ok_or_else(|| format!("{address} did not answer with a package's tags"))
}

/// Ask what is published, with the addresses the plugin at `root` names.
///
/// # Errors
/// No address is named, or one cannot be read.
pub fn ask(root: &Path) -> Result<Published, String> {
    let index = index(root)?;
    let plugin = row(root, ADDRESSES_FILE, "plugin")?;
    let screens = row(root, ADDRESSES_FILE, "screens")?;
    Ok(Published {
        plugin: tags(&index, &plugin)?.remove(LATEST),
        screens: tags(&index, &screens)?,
        at: crate::system::clock::epoch_now(),
    })
}

/// The newest screens published for `contract`, asking for the screens' tags alone; `None` when
/// none are.
///
/// # Errors
/// No address is named, or it cannot be read.
pub fn published_screens(root: &Path, contract: &str) -> Result<Option<String>, String> {
    let published = Published {
        plugin: None,
        screens: tags(&index(root)?, &row(root, ADDRESSES_FILE, "screens")?)?,
        at: crate::system::clock::epoch_now(),
    };
    Ok(published.screens_for(contract).map(str::to_owned))
}

fn index(root: &Path) -> Result<String, String> {
    match crate::system::env::var(INDEX_ENV) {
        Ok(index) if !index.is_empty() => Ok(index),
        _ => row(root, ADDRESSES_FILE, "index"),
    }
}

fn kept_file() -> Option<PathBuf> {
    crate::installed::core_release::user_data().map(|d| d.join(KEPT_FILE))
}

/// The last answer kept; `None` before the first.
///
/// # Errors
/// The file is there and cannot be read, or does not hold an answer.
pub fn kept() -> Result<Option<Published>, String> {
    let Some(file) = kept_file() else {
        return Ok(None);
    };
    let text = match crate::system::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", file.display())),
    };
    serde_json::from_str(&text)
        .ok()
        .and_then(|kept| Published::from_json(&kept))
        .map(Some)
        .ok_or_else(|| format!("{} holds no update answer", file.display()))
}

/// Keep `published` as the last answer.
///
/// # Errors
/// No per-user folder is set, or the file cannot be written.
pub fn keep(published: &Published) -> Result<(), String> {
    let file = kept_file().ok_or("no per-user folder is set")?;
    let text = published.to_json().to_string();
    file.parent()
        .map_or(Ok(()), crate::system::fs::create_dir_all)
        .and_then(|()| crate::system::write::replace(&file, &text))
        .map_err(|e| format!("cannot write {}: {e}", file.display()))
}

/// The release of the screens a plugin copy ships with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedScreens {
    pub version: String,
    pub contract: String,
}

/// The screens the plugin at `root` names; `None` when it names none.
#[must_use]
pub fn named_screens(root: &Path) -> Option<NamedScreens> {
    const FILE: &str = "runtime/ui-release.tsv";
    Some(NamedScreens {
        version: row(root, FILE, "version").ok()?,
        contract: row(root, FILE, "contract").ok()?,
    })
}

/// A host's copy of the plugin, older than another that is there to have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Behind {
    pub host: &'static str,
    /// The account whose settings hold it; `None` for the person's usual ones.
    pub connection: Option<String>,
    pub version: String,
    pub newest: String,
}

/// The hosts whose copy is older than `published`, or than the newest copy another host has.
#[must_use]
pub fn behind(published: Option<&str>) -> Vec<Behind> {
    let copies: Vec<Copy> = crate::host::hosts::names()
        .into_iter()
        .flat_map(|host| {
            let accounts = accounts::added(host).into_iter();
            std::iter::once((host, None, None))
                .chain(accounts.map(move |(id, folder)| (host, Some(id), Some(folder))))
        })
        .filter_map(|(host, connection, account)| {
            let found = crate::installed::installs::integration_in(host, account.as_deref());
            Some(Copy {
                host,
                connection,
                version: crate::installed::plugin::version(found.root()?, Some(host)),
            })
        })
        .collect();
    older(&copies, published)
}

/// A copy of the plugin one of the hosts has.
struct Copy {
    host: &'static str,
    connection: Option<String>,
    version: String,
}

fn older(copies: &[Copy], published: Option<&str>) -> Vec<Behind> {
    let newest = copies
        .iter()
        .map(|copy| copy.version.as_str())
        .chain(published)
        .filter_map(|v| Version::parse(v).map(|parsed| (parsed, v)))
        .max()
        .map(|(_, v)| v);
    let Some(newest) = newest else {
        return Vec::new();
    };
    copies
        .iter()
        .filter(|copy| newer(newest, &copy.version))
        .map(|copy| Behind {
            host: copy.host,
            connection: copy.connection.clone(),
            version: copy.version.clone(),
            newest: newest.to_owned(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(host: &'static str, version: &str) -> Copy {
        Copy {
            host,
            connection: None,
            version: version.to_owned(),
        }
    }

    #[test]
    fn a_copy_is_behind_the_release_or_the_newest_copy_by_number() {
        let copies = [copy("claude", "0.9.0"), copy("codex", "0.10.0")];
        let behind = |published| {
            older(&copies, published)
                .into_iter()
                .map(|b| (b.host, b.newest))
                .collect::<Vec<_>>()
        };
        assert_eq!(behind(None), [("claude", "0.10.0".to_owned())]);
        assert_eq!(
            behind(Some("0.11.0")),
            [
                ("claude", "0.11.0".to_owned()),
                ("codex", "0.11.0".to_owned())
            ]
        );
        // A copy from a later build than the last answer is not asked to go back.
        assert_eq!(behind(Some("0.8.0")), [("claude", "0.10.0".to_owned())]);
    }

    #[test]
    fn a_copy_that_states_no_version_is_not_called_old() {
        assert_eq!(older(&[copy("cursor", "unknown")], Some("1.0.0")), vec![]);
    }

    #[test]
    fn screens_are_found_by_the_contract_they_fit() {
        let published = Published {
            at: 0,
            plugin: None,
            screens: Tags::from([
                ("latest".to_owned(), "2.0.0".to_owned()),
                ("contract-0123456789abcdef".to_owned(), "1.4.0".to_owned()),
            ]),
        };
        assert_eq!(
            published.screens_for("0123456789abcdef0123456789"),
            Some("1.4.0")
        );
        assert_eq!(published.screens_for("ffffffffffffffffffff"), None);
    }
}
