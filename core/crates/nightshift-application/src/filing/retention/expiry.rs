//! When a record's time is over: by its age, or because a summary of it stands.

use std::path::{Path, PathBuf};

use nightshift_domain::bytes::size;
use nightshift_domain::layout::{
    HISTORY_DELIVERY_FOLDER, HISTORY_SUBJECTS_FOLDER, RECEIPTS_FOLDER, RUNTIME_FOLDER,
};
use nightshift_domain::retention::{self as rules, Category, Past};

use super::units::{filed_paths, index_names, measure, parts_of, Unit};
use crate::app::records::has_extension;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::said::{said, Said};

/// What makes an item a candidate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Basis {
    /// The owner's retention policies.
    #[default]
    Policies,
    /// A delivery summary in the condensed history that can be checked against the filed shift's
    /// own list, whatever the policies say.
    Condensed,
    /// What programs wrote while a filed shift was worked, whatever the policies say: it is nearly
    /// all of an archive's size, and no written record is among it.
    Raw,
    /// The runtime logs of filed shifts: what the agents' programs printed, the event logs and the
    /// watchman's logs. Evidence and every written record stay.
    Logs,
}

/// What the rule that makes a condensed shift a candidate is called.
const CONDENSED: &str = "condensed";

/// What the rule that makes a filed shift's raw data a candidate is called.
const RAW: &str = "raw";

/// A log by its key in the layout, and what it is to a person.
pub type RawLog = (&'static str, fn() -> Said);

/// The logs programs wrote inside a filed shift, by the key of each, and what each is to a person.
pub const RAW_LOGS: [RawLog; 3] = [
    ("worker-output", || {
        said!(
            "rawAgentLog",
            "what an agent's program printed while it worked; its receipt says what came of it"
        )
    }),
    ("events", || {
        said!(
            "rawEvents",
            "the event log a replay of the shift is drawn from; without it the shift cannot be replayed"
        )
    }),
    ("watchman-log", || {
        said!(
            "rawWatchmanLog",
            "what the watchman printed while it looked after the shift"
        )
    }),
];

/// What the rest of a filed shift is to a person.
pub(super) const WRITTEN: &str =
    "the written records: receipts, lists, decisions, shift logs and what the shift used";

/// Why an item is a candidate: each rule that makes it one, and what that says of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Expiry {
    pub(super) rules: Vec<String>,
    pub(super) reasons: Vec<Said>,
}

impl Expiry {
    /// A candidate by `rule` alone.
    fn by(rule: &str, reason: Said) -> Self {
        Self {
            rules: vec![rule.to_owned()],
            reasons: vec![reason],
        }
    }
}

impl From<rules::Expiry> for Expiry {
    fn from(e: rules::Expiry) -> Self {
        Self {
            rules: e.rules,
            reasons: e.past.iter().map(past_limit).collect(),
        }
    }
}

/// What the limit of a policy says of an item that is past it.
fn past_limit(past: &Past) -> Said {
    match past {
        Past::Age {
            policy,
            days,
            keeps,
        } => said!(
            "pastAge",
            "{days} days old; {policy} keeps {keeps} days",
            days = days,
            policy = policy,
            keeps = keeps
        ),
        Past::Count {
            policy,
            number,
            keeps,
        } => said!(
            "pastCount",
            "number {number} from the newest; {policy} keeps the newest {keeps}",
            number = number,
            policy = policy,
            keeps = keeps
        ),
        Past::Size {
            policy,
            total,
            keeps,
        } => said!(
            "pastSize",
            "{total} with everything newer; {policy} keeps {keeps}",
            total = size(*total),
            policy = policy,
            keeps = size(*keeps)
        ),
    }
}

/// Whether the archive folder `u` was only claimed: beside its claim it holds the files a program
/// keeps for itself, and nothing a person or an agent wrote.
fn left_behind(u: &Unit) -> bool {
    let runtime = format!("{}/{RUNTIME_FOLDER}/", u.rel);
    let claim = format!("{}/{}", u.rel, crate::filing::shift_folder::CLAIM);
    u.category == Category::FiledShifts
        && u.links.is_empty()
        && u.files.iter().any(|(rel, _, _)| *rel != claim)
        && u.files.iter().all(|(rel, _, _)| {
            *rel == claim || (rel.starts_with(&runtime) && !has_extension(rel, "md"))
        })
}

/// Whether the evidence `u` was filed beside a receipt and holds no page a person or an agent
/// wrote: findings, notes and reports are written records.
fn raw_evidence(u: &Unit) -> bool {
    let beside_a_receipt = u
        .path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n == RECEIPTS_FOLDER);
    beside_a_receipt && !u.files.iter().any(|(rel, _, _)| has_extension(rel, "md"))
}

/// Why `u` is a candidate as raw data: a program wrote it, and it is part of a filed shift or all
/// that one left.
pub(super) fn raw_expiry(site: &Site, u: &Unit) -> Option<Expiry> {
    let reason = match u.category {
        Category::FiledShifts if left_behind(u) => said!(
            "rawInterrupted",
            "settings and usage readings left by a start of a shift that was interrupted; no list, receipt or log is with them"
        ),
        Category::Evidence if raw_evidence(u) => said!(
            "rawEvidence",
            "files kept as evidence beside a receipt, such as screenshots and what a check printed"
        ),
        Category::RuntimeLogs => {
            let (_, reason) = RAW_LOGS.iter().find(|(key, _)| {
                site.table()
                    .rows()
                    .iter()
                    .filter(|row| row.key == *key)
                    .filter_map(|row| row.path.rsplit('/').next())
                    .any(|name| u.path.file_name().is_some_and(|n| n == name))
            })?;
            reason()
        }
        _ => return None,
    };
    if u.category != Category::FiledShifts {
        u.shift.as_ref()?;
    }
    Some(Expiry::by(RAW, reason))
}

/// How many bytes of the filed shift in the archive folder `dir` are raw data: what programs wrote,
/// apart from its written records.
#[must_use]
pub fn raw_bytes(site: &Site, dir: &Path) -> u64 {
    let ns = site.state().root();
    let Some(shift) = measure(ns, dir.to_path_buf(), Category::FiledShifts, None, None) else {
        return 0;
    };
    parts_of(site, dir, &shift, &index_names(site))
        .iter()
        .filter(|u| raw_expiry(site, u).is_some())
        .map(|u| u.bytes)
        .sum()
}

/// Where the condensed history keeps its summaries and details, under the archive root `root`.
pub(super) fn condensed_folder(root: &Path) -> PathBuf {
    root.join(HISTORY_SUBJECTS_FOLDER)
}

/// The delivery summary of the filed shift `u`; `None` for one whose history was never condensed.
pub(super) fn summary_of(u: &Unit) -> Option<PathBuf> {
    let name = u.path.file_name()?.to_string_lossy();
    let file = condensed_folder(u.path.parent()?)
        .join(HISTORY_DELIVERY_FOLDER)
        .join(format!("{name}.md"));
    is_plain_file(&file).then_some(file)
}

/// Why the filed shift `u` is a candidate once its history is condensed: its delivery summary is
/// there, and so is the list it is checked against.
pub(super) fn condensed_expiry(site: &Site, u: &Unit) -> Option<Expiry> {
    let checked = u.category == Category::FiledShifts
        && summary_of(u).is_some()
        && filed_paths(site, &u.path, "punch-list")
            .iter()
            .any(|list| is_plain_file(list) && crate::shift::punch_file::read(list).is_ok());
    checked.then(|| {
        Expiry::by(
            CONDENSED,
            said!(
                "summaryCovers",
                "its delivery summary covers every item it completed"
            ),
        )
    })
}
