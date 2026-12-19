//! An item's several attempts on disk: the helper runs that work its lanes, each attempt's own
//! account, and the record of every lane and verdict, `attempts.md` in the receipt's own folder.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::attempts::{self, Lane, Record};
use nightshift_domain::run_records::HelperRole;

use crate::helpers;
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// The record's file name inside a receipt's folder.
pub const FILE: &str = "attempts.md";
/// The folder inside a receipt's folder that holds each attempt's own account.
pub const FOLDER: &str = "attempts";
/// Where a run notes the verdicts its shift was already told about.
const TOLD: &str = "attempts-told";

/// The attempts record of the item whose receipt is `base`, in the site's run.
#[must_use]
pub fn file(site: &Site, base: &str) -> PathBuf {
    crate::receipts::dir(site).join(base).join(FILE)
}

/// Where attempt `lane` writes its own account, relative to the receipt's folder.
#[must_use]
pub fn account_name(lane: u32) -> String {
    format!("{FOLDER}/attempt-{lane}.md")
}

/// The file attempt `lane` of the item whose receipt is `base` writes its own account to.
#[must_use]
pub fn account(site: &Site, base: &str, lane: u32) -> PathBuf {
    crate::receipts::dir(site)
        .join(base)
        .join(account_name(lane))
}

/// The record a file holds; an empty one for a file that is not there.
#[must_use]
pub fn load(file: &Path) -> Record {
    if !is_plain_file(file) {
        return Record::default();
    }
    fs::read_to_string(file).map_or_default(|text| attempts::parse(&text))
}

/// Write the record under the item's label.
///
/// # Errors
/// The folder cannot be made or the file written.
pub fn save(file: &Path, label: &str, record: &Record) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    crate::write::replace(file, &attempts::render(label, record))
}

/// The role, parent and item of the site's own run, when it is a helper of some kind.
#[must_use]
pub fn role_of(site: &Site) -> Option<(HelperRole, String, String)> {
    let run = site.selected_shift()?;
    let layout = site.layout();
    let parent = layout.helper_field(&run, "parent")?;
    let item = layout.helper_field(&run, "item")?;
    let role = layout
        .helper_field(&run, "role")
        .map_or(Some(HelperRole::Helper), |r| HelperRole::from_word(&r))?;
    Some((role, parent, item))
}

/// How one lane stands now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneState {
    Running,
    Ended,
    /// Its worker is gone and its run has not ended: stopped, or failed.
    Stopped,
}

impl LaneState {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Ended => "ended",
            Self::Stopped => "stopped",
        }
    }
}

/// One lane as its helper run stands now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneNow {
    pub number: u32,
    pub run: String,
    pub seat: String,
    pub state: LaneState,
    pub branch: String,
    /// The commits on its branch; empty when its worktree cannot be read.
    pub commits: String,
    pub dirty: bool,
}

fn lane_state(site: &Site, helper: &str) -> LaneState {
    let ended = site
        .for_shift(helper)
        .path("ended")
        .is_some_and(|e| is_plain_file(&e));
    if ended {
        LaneState::Ended
    } else if helpers::running(site, helper) {
        LaneState::Running
    } else {
        LaneState::Stopped
    }
}

/// The lanes of `item` in the run `parent` that have a helper run, in lane order: its attempts,
/// or with `judges` the models that judge them.
#[must_use]
pub fn lanes(site: &Site, parent: &str, item: &str, judges: bool) -> Vec<LaneNow> {
    let layout = site.layout();
    let mut out: Vec<LaneNow> = helpers::of(site, parent)
        .into_iter()
        .filter(|h| layout.helper_field(h, "item").as_deref() == Some(item))
        .filter_map(|h| {
            let role = HelperRole::from_word(&layout.helper_field(&h, "role")?)?;
            let ((HelperRole::Attempt(number), false) | (HelperRole::Judge(number), true)) =
                (role, judges)
            else {
                return None;
            };
            let (commits, dirty) = helpers::commits(site, &h).unwrap_or_default();
            Some(LaneNow {
                number,
                seat: layout.helper_field(&h, "seat").unwrap_or_default(),
                state: lane_state(site, &h),
                branch: helpers::branch(site, &h).unwrap_or_default(),
                commits,
                dirty,
                run: h,
            })
        })
        .collect();
    out.sort_by_key(|l| l.number);
    out
}

/// The lanes as the record keeps them: each attempt's seat, run, branch and commits, how it
/// ended, and its own account when it wrote one.
#[must_use]
pub fn snapshot(site: &Site, parent: &str, item: &str, base: &str) -> Vec<Lane> {
    lanes(site, parent, item, false)
        .into_iter()
        .map(|l| Lane {
            number: l.number as usize,
            seat: l.seat,
            run: l.run,
            branch: l.branch,
            commits: l.commits,
            state: l.state.word().to_owned(),
            account: if is_plain_file(&account(site, base, l.number)) {
                account_name(l.number)
            } else {
                String::new()
            },
        })
        .collect()
}

/// What the shift is told about a verdict a person gave on one of its items, once: which attempt
/// to take. The note of what was told sits with the run's own runtime files.
#[must_use]
pub fn notice(site: &Site) -> String {
    let Some(told_file) = site
        .path("armed")
        .and_then(|armed| armed.parent().map(|dir| dir.join(TOLD)))
    else {
        return String::new();
    };
    let Some(text) = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
    else {
        return String::new();
    };
    let told = fs::read_to_string(&told_file).unwrap_or_default();
    let mut next = told.clone();
    let mut lines = Vec::new();
    for item in nightshift_domain::punch::items(&text) {
        if item.id.is_empty() || attempts::of_label(&text, &item.label).is_none() {
            continue;
        }
        let base = crate::receipts::base(site, &item.label, Some(&item.id));
        let record = load(&file(site, &base));
        let Some(verdict) = record.chosen() else {
            continue;
        };
        let key = format!("{} {} {}", item.id, verdict.at, verdict.take);
        if !verdict.by.contains("person") || told.lines().any(|l| l == key) {
            continue;
        }
        next.push_str(&key);
        next.push('\n');
        lines.push(format!(
            "attempts: {} Item {} ({}): merge that attempt's branch, run the item's gates, and finish the item; `ns attempts show --item {}` lists the branches.",
            verdict.sentence(),
            item.label,
            item.id,
            item.id
        ));
    }
    if lines.is_empty() {
        return String::new();
    }
    if let Err(e) = crate::write::replace(&told_file, &next) {
        // Said again at the next pulse rather than said and not noted.
        eprintln!(
            "nightshift: the verdicts told to the shift were not noted in {}: {e}",
            told_file.display()
        );
    }
    lines.join("\n")
}
