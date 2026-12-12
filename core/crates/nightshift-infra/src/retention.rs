//! History retention: which filed shifts and runtime logs have outlived the owner's rules, and
//! their removal. Only Archive calls it; nothing is eligible until the owner sets a rule above 0,
//! and nothing is removed while any run is armed.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{run_dir, runs};
use nightshift_domain::punch::count_boxes;
use nightshift_domain::rules::Kind;

use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};

/// What a retention rule covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    RuntimeLog,
    Archive,
}

impl Rule {
    /// The rule's name in the rules file's `retention` block.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::RuntimeLog => "runtimeLogDays",
            Self::Archive => "archiveDays",
        }
    }

    /// The rule as an eligible path names it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::RuntimeLog => "runtime-log",
            Self::Archive => "archive",
        }
    }

    fn env(self) -> &'static str {
        match self {
            Self::RuntimeLog => "NIGHTSHIFT_RETENTION_RUNTIME_LOG_DAYS",
            Self::Archive => "NIGHTSHIFT_RETENTION_ARCHIVE_DAYS",
        }
    }
}

/// The days a rule keeps; 0 keeps forever. The session's override answers first.
#[must_use]
pub fn days(site: &Site, rule: Rule) -> String {
    if let Some(v) = std::env::var(rule.env()).ok().filter(|v| !v.is_empty()) {
        return v;
    }
    let raw = site
        .path("rules")
        .filter(|p| p.is_file())
        .and_then(|p| crate::rules_loader::ingest(&p).ok())
        .and_then(|rows| {
            rows.into_iter()
                .find(|r| {
                    r.p1 == "retention"
                        && r.p2 == rule.key()
                        && r.p3.is_empty()
                        && r.kind == Kind::Number
                })
                .map(|r| r.value)
        })
        .unwrap_or_default();
    if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
        raw
    } else {
        "0".to_owned()
    }
}

/// The run that is armed, `workspace` for a single-shift layout, `None` when nothing is.
#[must_use]
pub fn armed_run(site: &Site) -> Option<String> {
    let rel = site.table().path_at(
        nightshift_domain::layout::layout_version(site.state()),
        "armed",
    )?;
    let ns = site.state().root();
    if let Some(rest) = rel.strip_prefix("runs/*/") {
        return runs(site.state())
            .into_iter()
            .find(|r| run_dir(site.state(), r).is_some_and(|d| ns.join(d).join(rest).is_file()));
    }
    ns.join(rel).is_file().then(|| "workspace".to_owned())
}

/// `rel` inside the state folder, as its physical path, when it names a plain file or folder
/// there and no link leads out of it.
#[must_use]
pub fn under(site: &Site, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || nightshift_domain::path_text::is_absolute(rel) || rel.contains("..") {
        return None;
    }
    let ns = site.state().root();
    let root = fs::canonicalize(ns).ok()?;
    let path = ns.join(rel);
    if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
        return None;
    }
    let canon = if path.is_dir() {
        fs::canonicalize(&path).ok()?
    } else if path.is_file() {
        let parent = path.parent().and_then(|p| fs::canonicalize(p).ok())?;
        let file = parent.join(path.file_name()?);
        if !is_plain_file(&file) {
            return None;
        }
        file
    } else {
        return None;
    };
    canon
        .starts_with(&root)
        .then_some(canon)
        .filter(|c| *c != root)
}

/// Whole days since `path` last changed.
fn age_days(path: &Path) -> Option<u64> {
    let changed = fs::metadata(path).ok()?.modified().ok()?;
    let secs = changed
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let now = u64::try_from(crate::clock::epoch_now()).ok()?;
    Some(now.saturating_sub(secs) / 86400)
}

/// Whether a filed folder still holds work: an armed marker, or, when no shift claimed it, an
/// open box in its punch list or shipped list.
#[must_use]
pub fn has_open_work(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    if fs::symlink_metadata(dir.join(".shift-armed")).is_ok() {
        return true;
    }
    if is_plain_file(&dir.join(".shift-id")) {
        return false;
    }
    ["punch-list.md", "shipped.md"].iter().any(|name| {
        let f = dir.join(name);
        is_plain_file(&f) && fs::read_to_string(&f).is_ok_and(|t| count_boxes(&t, ' ') > 0)
    })
}

/// Whether a name under the archive root is one a shift is filed as: a date, a date with a shift
/// number, or any folder a shift claimed.
fn filed_name(dir: &Path, name: &str) -> bool {
    let date = |s: &str| {
        let b = s.as_bytes();
        b.len() == 10
            && b.iter().enumerate().all(|(i, c)| {
                if i == 4 || i == 7 {
                    *c == b'-'
                } else {
                    c.is_ascii_digit()
                }
            })
    };
    if date(name) {
        return true;
    }
    if name.len() > 17 && date(&name[..10]) {
        if let Some(n) = name[10..].strip_prefix("-shift-") {
            return n.starts_with(|c: char| ('1'..='9').contains(&c))
                && n.bytes().all(|b| b.is_ascii_digit());
        }
    }
    is_plain_file(&dir.join(".shift-id"))
}

/// A path the rules make eligible: the rule, the path relative to the state folder, its age and
/// the days the rule keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eligible {
    pub rule: Rule,
    pub rel: String,
    pub age: u64,
    pub days: String,
}

/// Every path the owner's rules make eligible, the runtime log first, then filed shifts by name.
#[must_use]
pub fn eligible(site: &Site) -> Vec<Eligible> {
    let ns = site.state().root();
    if !ns.is_dir() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let log_days = days(site, Rule::RuntimeLog);
    let arch_days = days(site, Rule::Archive);
    let number = |d: &str| d.parse::<u64>().unwrap_or(0);
    if number(&log_days) > 0 {
        if let Some(rel) = site.layout().relative("scheduled-log", "") {
            if fs::symlink_metadata(ns.join(&rel)).is_ok() {
                if let Some(age) = under(site, &rel).and_then(|p| age_days(&p)) {
                    if age >= number(&log_days) {
                        out.push(Eligible {
                            rule: Rule::RuntimeLog,
                            rel,
                            age,
                            days: log_days.clone(),
                        });
                    }
                }
            }
        }
    }
    if number(&arch_days) == 0 {
        return out;
    }
    let Some(root) = crate::archive::root(site) else {
        return out;
    };
    let archive = root
        .strip_prefix(ns)
        .map_or_else(|_| root.display().to_string(), |r| r.display().to_string());
    if !ns.join(&archive).is_dir() {
        return out;
    }
    let mut names: Vec<String> = fs::read_dir(ns.join(&archive))
        .map(|e| {
            e.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    names.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    for name in names {
        let rel = format!("{archive}/{name}");
        if rel.chars().any(char::is_control) {
            continue;
        }
        let dir = ns.join(&rel);
        if !filed_name(&dir, &name) || !is_plain_folder(&dir) {
            continue;
        }
        let Some(path) = under(site, &rel) else {
            continue;
        };
        if has_open_work(&path) {
            continue;
        }
        let Some(age) = age_days(&path) else { continue };
        if age >= number(&arch_days) {
            out.push(Eligible {
                rule: Rule::Archive,
                rel,
                age,
                days: arch_days.clone(),
            });
        }
    }
    out
}

/// Why a removal stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    /// A run is armed.
    Armed,
    /// A target was refused or could not be removed.
    Failed(String),
}

/// Remove every eligible path, re-checking each just before it goes.
///
/// # Errors
/// A run is armed, or a target is refused or could not be removed.
pub fn apply(site: &Site) -> Result<(), Stopped> {
    if !site.state().root().is_dir() {
        return Err(Stopped::Failed("no state folder".to_owned()));
    }
    if armed_run(site).is_some() {
        return Err(Stopped::Armed);
    }
    for e in eligible(site) {
        let path = under(site, &e.rel)
            .ok_or_else(|| Stopped::Failed(format!("{} is not inside .nightshift/", e.rel)))?;
        match e.rule {
            Rule::RuntimeLog if is_plain_file(&path) => fs::remove_file(&path),
            Rule::Archive if is_plain_folder(&path) && !has_open_work(&path) => {
                fs::remove_dir_all(&path)
            }
            _ => {
                return Err(Stopped::Failed(format!(
                    "{} is no longer what was listed",
                    e.rel
                )))
            }
        }
        .map_err(|err| Stopped::Failed(format!("{} was not removed: {err}", e.rel)))?;
    }
    Ok(())
}
