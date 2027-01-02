//! What the Coordinator decides about a worktree whose work is merged: changes in it that nobody
//! committed, and a program still at work in it. It is told of each file and each program once, in
//! its conversation and before the shift ends, and the worktree goes once it has decided.

use std::path::{Path, PathBuf};

use nightshift_domain::agent_line;
use nightshift_domain::worktree_keep::{named, Choice, Keep, Pending};

use crate::checkout::worktree_cleanup::{
    at, builders, enabled, lock, look, note, rule, standing, told, untold, Fate, Looked, When,
    BUSY, VERB,
};
use crate::checkout::worktree_contents::Occupants;
use crate::checkout::worktree_release;
use crate::crew::resources;
use crate::project::site::Site;
use crate::record::records;
use crate::shift::shift_log;

/// The records of the worktrees whose items are ticked, each with its Builder and repository.
fn done(site: &Site) -> Vec<(String, String, PathBuf)> {
    builders(site)
        .into_iter()
        .filter(|(_, ticked)| *ticked)
        .flat_map(|(agent, _)| {
            standing(site, &agent)
                .into_iter()
                .map(move |(repository, record)| (agent.clone(), repository, record))
        })
        .collect()
}

/// What the Coordinator is asked about the worktree of `agent` at `path`.
fn question(shift: &str, agent: &str, path: &str, choice: Choice, why: &str) -> String {
    let who = agent_line::words(agent);
    let what = match choice {
        Choice::Changes => format!("Discard them with `ns {VERB} --shift {shift} --worktree \"{path}\"`, which names what goes, or check them, commit them there and merge them with `ns integrate`. Later items build on top of the merged work, so what was left out of it usually has no value any more"),
        Choice::Program => "Stop it, or leave it when there is a reason to. The work there is merged, so a program still running there soon runs an outdated version".to_owned(),
    };
    format!("The work of {who} is merged and its worktree {path} stays for you to decide: {why}. {what}; look first, there are exceptions. Write in the shift log what you chose and why. The folder goes by itself after that.")
}

/// Each worktree the Coordinator has to decide about and was not told of, said once.
#[must_use]
pub fn notice(site: &Site) -> String {
    let asked: Vec<_> = done(site)
        .into_iter()
        .filter_map(|(agent, _, record)| untold(&record).map(|asked| (agent, record, asked)))
        .collect();
    if asked.is_empty() || enabled(site) != Ok(true) {
        return String::new();
    }
    let shift = site.selected_shift().unwrap_or_default();
    asked
        .into_iter()
        .map(|(agent, record, asked)| {
            if let Err(e) = told(&record, &asked.asks) {
                eprintln!("ns: {} was not written: {e}", record.display());
            }
            let path = records::field(&record, "path").unwrap_or_default();
            question(&shift, &agent, &path, asked.choice, &asked.why)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the Coordinator still has to decide before the shift ends, looked at now; `None` when that
/// is nothing it was not told of already.
#[must_use]
pub fn before_the_end(site: &Site) -> Option<String> {
    if site.parent_shift().is_some() || enabled(site) != Ok(true) {
        return None;
    }
    for (agent, repository, record) in done(site) {
        let looked = look(site, &agent, &repository, &record, When::Asked);
        if matches!(&looked.fate, Fate::Kept(why) if why.choice().is_some()) {
            note(site, &record, &looked);
        }
    }
    Some(notice(site)).filter(|said| !said.is_empty())
}

/// Take away the worktree at `path` of a shift that is not filed, with the changes `approval` stands
/// for: the Coordinator looked at them and discards them, `why` in its own words. `None` when no
/// Builder of the shift has it.
///
/// # Errors
/// Merged worktrees stay by the owner's choice, another cleanup holds the lock too long, or what is
/// in the worktree is not what was looked at.
pub fn discard(
    site: &Site,
    path: &Path,
    approval: &str,
    why: &str,
) -> Result<Option<Looked>, String> {
    let Some((agent, repository, record)) = at(site, path) else {
        return Ok(None);
    };
    if !enabled(site)? {
        return Err(format!("{} is off, so every worktree stays", rule()));
    }
    let _held = lock(site, When::Chosen)?.ok_or(BUSY)?;
    let mut looked = look(site, &agent, &repository, &record, When::Asked);
    if !matches!(&looked.fate, Fate::Kept(kept) if kept.choice() == Some(Choice::Changes)) {
        // Free to go without a loss, or kept for something an approval does not cover.
        looked = look(site, &agent, &repository, &record, When::Chosen);
        note(site, &record, &looked);
        return Ok(Some(looked));
    }
    let files = worktree_release::loss(site.workspace(), &record, &Occupants::default())
        .map_err(|kept| kept.to_string())?
        .files;
    // The owner's teardown may need the folder it prepared.
    if resources::release(&site.for_shift(&agent)).is_err() {
        looked.fate = Fate::Kept(Keep::Waiting(Pending::Teardown));
        note(site, &record, &looked);
        return Ok(Some(looked));
    }
    worktree_release::lose(site.workspace(), &record, approval)?;
    shift_log::note(
        site,
        &format!(
            "discarded in the worktree of {}: {} - {}",
            agent_line::words(&agent),
            named(&files),
            why.replace('\n', " ")
        ),
    );
    looked.fate = Fate::Removed;
    note(site, &record, &looked);
    Ok(Some(looked))
}
