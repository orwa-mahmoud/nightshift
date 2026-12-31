//! The commits of one item in its receipt, by repository: what each changed, who built it and who
//! made the commit, which are two people when the Coordinator commits a Builder's edits.

use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::path::Path;

use nightshift_domain::agent_line;
use nightshift_domain::competition::cell;

use crate::checkout::checkouts;
use crate::checkout::git;
use crate::checkout::work_target;
use crate::crew::agents;
use crate::crew::integration::{parts, Part};
use crate::project::site::Site;
use crate::project::work_mode::WorkMode;
use crate::receipt::receipt_files::write_block;

/// The block's name in a receipt.
const BLOCK: &str = "commits";

/// One commit: its short hash, what it says and who made it.
struct Made {
    hash: String,
    short: String,
    subject: String,
    by: String,
}

/// The commits of `range` in `dir`, oldest first, merges left out.
fn made(dir: &Path, range: &str, more: &[&str]) -> Vec<Made> {
    let mut args = vec![
        "log",
        "--no-merges",
        "--reverse",
        "--format=%H%x09%h%x09%cn%x09%s",
    ];
    args.extend(more);
    args.push(range);
    let Ok((_, said)) = git::exchange(dir, &args, b"", |code| code == 0) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&said)
        .lines()
        .filter_map(|line| {
            let mut cells = line.splitn(4, '\t');
            Some(Made {
                hash: cells.next()?.to_owned(),
                short: cells.next()?.to_owned(),
                by: cells.next()?.to_owned(),
                subject: cells.next()?.to_owned(),
            })
        })
        .collect()
}

/// The host and model the Builder `agent` ran on, as a person reads them.
fn builder(site: &Site, agent: &str) -> String {
    let field = |key| agents::worker_result(site, agent, key).unwrap_or_default();
    let (host, model) = (field("host"), field("model"));
    let seat = [host, model]
        .into_iter()
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if seat.is_empty() {
        agent.to_owned()
    } else {
        format!("{agent} ({seat})")
    }
}

/// Write the commits of the item its receipt `receipt` is about: those of the Builder `agent`,
/// and those the shift made itself since its last tick. Nothing when there is neither.
///
/// # Errors
/// The receipt could not be written.
pub fn write(site: &Site, receipt: &Path, agent: Option<&str>) -> std::io::Result<()> {
    if !receipt.holds_file() {
        return Ok(());
    }
    let theirs: Vec<Part> = agent
        .and_then(|name| parts(site, name).ok())
        .unwrap_or_default();
    let mut rows = String::new();
    let mut row = |repository: &str, commit: &Made, built: &str| {
        put!(
            rows,
            "| {} | `{}` {} | {} | {} |\n",
            cell(if repository.is_empty() {
                "—"
            } else {
                repository
            }),
            commit.short,
            cell(&commit.subject),
            cell(built),
            cell(&commit.by)
        );
    };
    for p in &theirs {
        let who = builder(site, agent.unwrap_or_default());
        for commit in made(
            &p.history,
            &format!("{}..refs/heads/{}", p.base, p.branch),
            &[],
        ) {
            // Catching up with the shift brought in commits others made.
            if p.built.contains(&commit.hash) {
                row(&p.repository, &commit, &who);
            }
        }
    }
    let several = work_target::work_mode(site) == Some(WorkMode::Workspace);
    for c in checkouts::recorded(site)
        .unwrap_or_default()
        .iter()
        .filter(|_| several)
    {
        // The first parents alone: what a merge brought in is its Builder's.
        let range = format!("{}..HEAD", c.ticked());
        let built = |hash: &str| {
            theirs
                .iter()
                .any(|p| p.repository == c.repository && p.built.contains(hash))
        };
        for commit in made(&c.worktree.path, &range, &["--first-parent"]) {
            if !built(&commit.hash) {
                row(&c.repository, &commit, agent_line::COORDINATOR);
            }
        }
    }
    if rows.is_empty() {
        return Ok(());
    }
    write_block(
        receipt,
        BLOCK,
        &format!(
            "## Commits\n\n| Repository | Commit | Built by | Committed by |\n| --- | --- | --- | --- |\n{rows}"
        ),
    )
}

/// Write the commits of a workspace's item `label` as it is ticked.
///
/// # Errors
/// As [`write`].
pub fn tick(site: &Site, label: &str) -> std::io::Result<()> {
    if work_target::work_mode(site) != Some(WorkMode::Workspace) {
        return Ok(());
    }
    let id = nightshift_domain::punch::item_id_for(&crate::shift::punch_file::text(site), label);
    let shift = site.selected_shift().unwrap_or_default();
    let receipt =
        crate::receipt::receipts::path(site, label, (!id.is_empty()).then_some(id.as_str()));
    let base = receipt
        .file_stem()
        .map_or_default(|s| s.to_string_lossy().into_owned());
    let agent = crate::crew::reading::builder_of(site, &shift, &id, &base);
    write(site, &receipt, agent.as_deref())
}
