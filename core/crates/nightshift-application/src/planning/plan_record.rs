//! A plan's record: one line per action, appended and never rewritten, saying who proposed it,
//! who approved which revision, who started a shift from it and who reviewed the outcome.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::decision::SEPARATOR;
use nightshift_domain::person::{Actor, COMPUTER};
use nightshift_domain::punch::{contract_lines, digest, gates_block, items_normalised, shift_name};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::system::clock::{local_now, Precision};

/// A shift was started from the plan.
pub const STARTED: &str = "started";
/// Somebody else, or the same person on another computer, went on with that shift.
pub const GOES_ON: &str = "continued";
/// The actions a plan's record holds, in the order a plan goes through them.
pub const ACTIONS: [&str; 5] = ["proposed", "approved", STARTED, GOES_ON, "reviewed"];

/// The key a plan's `action` is signed and disputed by.
#[must_use]
pub fn action_key(action: &str) -> String {
    format!("plan.{action}")
}

/// The revision a plan is at, `<contract>.<gates>.<items>`: twelve hex digits of each part's
/// digest. Ticking a box changes no part.
#[must_use]
pub fn revision(plan: &str) -> String {
    let gates: Vec<String> = gates_block(plan).lines().map(str::to_owned).collect();
    let part = |d: String| d.chars().take(12).collect::<String>();
    format!(
        "{}.{}.{}",
        part(digest(&contract_lines(plan))),
        part(digest(&gates)),
        part(digest(&items_normalised(plan)))
    )
}

/// The revision of a plan with the item ids Start gives each item left out, so a staged plan and
/// the punch list a shift started from it compare alike.
pub(crate) fn unnumbered_revision(text: &str) -> String {
    let plain: Vec<&str> = text
        .split('\n')
        .map(nightshift_domain::punch::without_id)
        .collect();
    revision(&plain.join("\n"))
}

/// Every revision a record's lines name, ` · revision <r>`.
pub(crate) fn revisions_in(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|l| l.starts_with("- "))
        .flat_map(|l| l.split(" · "))
        .filter_map(|part| part.strip_prefix("revision "))
        .map(|r| r.trim_end_matches('\r').to_owned())
        .filter(|r| !r.is_empty())
        .collect()
}

/// Whether the plan record `text` holds an approval given to `revision`.
pub(crate) fn is_approved(text: &str, revision: &str) -> bool {
    let approvals: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("- approved · "))
        .collect();
    revisions_in(&approvals.join("\n")).contains(revision)
}

/// The record of the waiting plan `key`, inside its folder.
#[must_use]
pub fn file(site: &Site, key: &str) -> Option<PathBuf> {
    let folder = crate::planning::plans::find(site, key).map_or_else(|| key.to_owned(), |w| w.key);
    crate::planning::plans::path_in(site, "plan-history", &folder)
}

/// The record an earlier layout kept for the plan `key` outside its folder, under
/// `staging/records/`.
#[must_use]
pub fn staged_file(site: &Site, key: &str) -> Option<PathBuf> {
    site.path("plan-records")
        .map(|d| d.join(format!("{key}.md")))
}

/// What a line of the record says after the shift it is about, and what an earlier layout wrote.
const SHIFT: &str = "shift ";
const EARLIER_SHIFT: &str = "run ";

/// The part of a record's line that names the shift `name`.
#[must_use]
pub fn shift_field(name: &str) -> String {
    format!("{SHIFT}{name}")
}

/// The shift one part of a record's line names, in the current words or an earlier layout's.
#[must_use]
pub fn shift_named(part: &str) -> Option<&str> {
    part.strip_prefix(SHIFT)
        .or_else(|| part.strip_prefix(EARLIER_SHIFT))
}

/// The shift a line of the record says was started; `None` for a line of another action.
#[must_use]
pub fn started_shift(line: &str) -> Option<&str> {
    line.strip_prefix("- started · ")?
        .split(" · ")
        .filter_map(shift_named)
        .last()
        .map(|name| name.trim_end_matches('\r'))
        .filter(|name| !name.is_empty())
}

/// Whether the plan's record in the shift of `site` says the shift `name` was started.
#[must_use]
pub fn start_recorded(site: &Site, name: &str) -> bool {
    site.path("shift-plan-record").is_some_and(|f| {
        fs::read_to_string(f).is_ok_and(|t| t.lines().any(|l| started_shift(l) == Some(name)))
    })
}

/// Who a line of the record names when it holds no name.
pub const UNKNOWN: &str = "unknown";

/// The part of a line of the record that names the computer `name`, right after the revision.
fn computer_field(name: &str) -> String {
    format!("{COMPUTER} {name}")
}

/// Append one attributed line to `record`, at `plan`'s revision, creating the record under the
/// plan's heading.
///
/// # Errors
/// The record could not be written.
pub fn append(
    record: &Path,
    plan: &str,
    action: &str,
    who: &Actor,
    extras: &[String],
) -> io::Result<()> {
    let mut line = format!(
        "- {action} · {} · {} · revision {}",
        who.person,
        local_now(Precision::Minute),
        revision(plan)
    );
    let computer = (!who.computer.is_empty()).then(|| computer_field(&who.computer));
    for part in computer.iter().chain(extras) {
        line.push_str(SEPARATOR);
        line.push_str(part);
    }
    add_line(record, plan, &line)
}

/// Append `line` to `record`, creating it under the heading of the plan `plan`.
///
/// # Errors
/// The record could not be written.
pub fn add_line(record: &Path, plan: &str, line: &str) -> io::Result<()> {
    if let Some(dir) = record.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut text = if record.holds_file() {
        fs::read_to_string(record)?
    } else {
        format!("# Record — {}\n\n", shift_name(plan))
    };
    text.push_str(line);
    text.push('\n');
    fs::write(record, text)
}

/// The record of the shift the site names, with the one an earlier layout staged for the plan `key`
/// in it when that one is this shift's by what it says. Any other staged record stays where it is:
/// one of another plan of the same name, or one the project's repository holds.
///
/// # Errors
/// The layout keeps no shift record, the shift's record is not a plain file, or the move failed.
pub fn take(site: &Site, key: &str) -> io::Result<PathBuf> {
    let own = site
        .path("shift-plan-record")
        .ok_or_else(|| io::Error::other("this layout keeps no shift plan record"))?;
    let dir = site
        .selected_shift()
        .and_then(|name| nightshift_domain::layout::shift_dir(site.state(), &name));
    if let Some(dir) = dir.filter(|_| staged_file(site, key).is_some_and(|s| is_plain_file(&s))) {
        crate::record::older_records::settle::take(site, key, &dir).map_err(io::Error::other)?;
    }
    Ok(own)
}

/// One action line of a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub action: String,
    /// [`UNKNOWN`] for a line without a name.
    pub who: Actor,
    /// Empty when the line names none.
    pub revision: String,
}

/// The record's action lines, in its order.
#[must_use]
pub fn lines(file: &Path) -> Vec<Entry> {
    if !is_plain_file(file) {
        return Vec::new();
    }
    fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l
                .strip_suffix('\r')
                .unwrap_or(l)
                .strip_prefix("- ")?
                .split(SEPARATOR)
                .collect();
            let action = (*f.first()?).to_owned();
            if !ACTIONS.contains(&action.as_str()) {
                return None;
            }
            let is_rev = |s: &str| s.starts_with("revision ");
            let who = if f.len() >= 4 && !is_rev(f[1]) && !is_rev(f[2]) {
                let computer = f
                    .get(4)
                    .and_then(|p| p.strip_prefix(COMPUTER)?.strip_prefix(' '));
                Actor::new(f[1], computer.unwrap_or_default())
            } else {
                Actor::new(UNKNOWN, "")
            };
            let revision = f
                .iter()
                .skip(1)
                .filter_map(|p| p.strip_prefix("revision "))
                .next_back()
                .unwrap_or_default()
                .to_owned();
            Some(Entry {
                action,
                who,
                revision,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::revisions_in;

    #[test]
    fn a_record_names_each_revision_it_was_written_at() {
        let text = "# Record — Night\n\n- proposed · A · 2026-12-01 10:00 · revision a.b.c\n- started · A · 2026-12-02 10:00 · revision d.e.f · run night\nrevision x.y.z in prose\n";
        let revs: Vec<String> = revisions_in(text).into_iter().collect();
        assert_eq!(revs, ["a.b.c", "d.e.f"]);
    }
}
