//! The branch and the member settings a shift works with.

use std::path::Path;

use crate::checkout::branches::Branches;
use crate::checkout::checkouts;
use crate::checkout::git;
use crate::checkout::work_target;
use crate::project::site::Site;
use crate::shift::shift_branch;

use super::moving::worktree_ready;
use super::occupied::{length_kept, not_applied, started_anew};
use super::{first_line, ok, warn, write_line, Run};

/// The branch and the member settings the shift works with, kept with its runtime files.
pub(super) fn choices(r: &Run, live: Option<&str>) -> Result<(), u8> {
    let o = r.o;
    let branch_file = r.site.path("shift-branch").unwrap_or_default();
    if let (Some(pid), false) = (live, o.branch.is_empty()) {
        same_branch(r, &branch_file, pid)?;
    }
    if let Some(pid) = live {
        ok(&format!(
            "worker already running for {} (pid {pid})",
            r.name
        ));
        let kept = not_applied(r);
        for what in &kept {
            warn(what);
        }
        if !kept.is_empty() {
            println!("repair {}", started_anew(r));
        }
        length_kept(r)?;
        return Err(0);
    }
    if o.branch.is_empty() || !kept_on(r)? {
        if !o.branch.is_empty() {
            if write_line(&branch_file, &o.branch).is_err() {
                return Err(crate::verbs::refuse(
                    &format!("branch could not write {}", branch_file.display()),
                    Some(&crate::verbs::write_again(&r.site)),
                ));
            }
            ok(&format!("branch {}", o.branch));
        }
        keep_choice(r)?;
    }
    let selected = member_settings(r)?;
    if !selected.is_empty() {
        ok(&format!(
            "settings settings/{selected}.json over the team's rules.json, for this shift"
        ));
    }
    Ok(())
}

/// What the branch of the shift is beside the one asked for.
pub(super) enum InPlace {
    /// The shift's worktree is still to be made, on the one asked for.
    None,
    /// The one asked for, as the shift's record spells it.
    TheSame(String),
    /// Another, which can still take the name asked for.
    Renamable(String),
}

fn branch_unkept(site: &Site, why: &str) -> u8 {
    crate::verbs::refuse(
        &format!("branch {why}"),
        Some(&crate::verbs::write_again(site)),
    )
}

/// The branch the shift works on, beside the one asked for. Refuses one the shift cannot take. It
/// writes nothing of the shift's; for a shift with no worktree yet, it makes the empty folder
/// worktrees go in.
pub(super) fn branch_in_place(r: &Run) -> Result<InPlace, u8> {
    let (site, name) = (&r.site, &r.o.branch);
    let goes_on = |now: &str, why: &str| {
        crate::verbs::refuse(
            &format!("branch this shift goes on on {now}, not on {name}: {why}"),
            Some("run this again and name no branch (--branch)"),
        )
    };
    let own = checkouts::recorded(site).map_err(|why| branch_unkept(site, &why))?;
    let Some(first) = own.first() else {
        if !r.goes_on() {
            return worktree_ready(site, r.o, &r.snapshot).map(|()| InPlace::None);
        }
        let now = work_target::work_target(site)
            .ok()
            .and_then(|dir| git::branch(&dir))
            .unwrap_or_default();
        return if now == *name {
            Ok(InPlace::None)
        } else {
            Err(goes_on(&now, "it works in the checkout itself"))
        };
    };
    let now = &first.worktree.branch;
    if own
        .iter()
        .all(|c| Branches::of(&c.worktree.checkout).same(&c.worktree.branch, name))
    {
        return Ok(InPlace::TheSame(now.clone()));
    }
    if let Some(why) = shift_branch::settled(site) {
        return Err(goes_on(now, &why));
    }
    if let Some(why) = crate::verbs::name_branch::taken(&own, name) {
        return Err(goes_on(now, &why));
    }
    Ok(InPlace::Renamable(now.clone()))
}

/// Puts a shift that has a branch to work on onto the one asked for: it is that one, or it takes the
/// name while nothing is built on it. False for a shift that has none yet, whose worktree is still to
/// be made on it.
fn kept_on(r: &Run) -> Result<bool, u8> {
    let (site, name) = (&r.site, &r.o.branch);
    match branch_in_place(r)? {
        InPlace::None => return Ok(false),
        InPlace::TheSame(now) => {
            shift_branch::by_owner(site).map_err(|e| branch_unkept(site, &e.to_string()))?;
            ok(&format!("branch {now} already done"));
        }
        InPlace::Renamable(now) => {
            shift_branch::rename(site, name, shift_branch::NamedBy::Person)
                .map_err(|why| branch_unkept(site, &why))?;
            ok(&format!("branch {name}, which was {now}"));
        }
    }
    Ok(true)
}

/// Keeps who names the shift's branch: the owner, who did, or the Coordinator.
fn keep_choice(r: &Run) -> Result<(), u8> {
    let o = r.o;
    let kept = if o.branch.is_empty() {
        shift_branch::by_coordinator(&r.site, &o.instruction)
    } else {
        shift_branch::by_owner(&r.site).map(|()| true)
    };
    match kept {
        Ok(true) => Ok(()),
        Ok(false) => {
            if !o.instruction.is_empty() {
                warn("branch this shift's branch has its name already, so the instruction changes nothing");
            }
            Ok(())
        }
        Err(e) => Err(crate::verbs::refuse(
            &format!("branch how it is named could not be kept: {e}"),
            Some(&crate::verbs::write_again(&r.site)),
        )),
    }
}

/// Checks that the branch asked for is the one the shift's live worker (`pid`) already works on,
/// as `branch_file` records it.
fn same_branch(r: &Run, branch_file: &Path, pid: &str) -> Result<(), u8> {
    let own = checkouts::recorded(&r.site).unwrap_or_default();
    let recorded = own
        .first()
        .map_or_else(|| first_line(branch_file), |c| c.worktree.branch.clone());
    let is_it = own.first().map_or(recorded == r.o.branch, |c| {
        Branches::of(&c.worktree.checkout).same(&recorded, &r.o.branch)
    });
    if is_it {
        return Ok(());
    }
    let shown = if recorded.is_empty() {
        "the current checkout branch".to_owned()
    } else {
        recorded
    };
    Err(crate::verbs::refuse(
        &format!(
            "branch the shift {} already works on {shown} (worker pid {pid})",
            r.name
        ),
        Some("name no branch (--branch), or stop that worker first"),
    ))
}

/// The member settings the shift recorded, or none. Refuses a start that asks for others. It only
/// reads.
pub(super) fn settings_in_place(r: &Run) -> Result<String, u8> {
    let selected = first_line(&r.site.path("member-settings").unwrap_or_default());
    let names_others = !r.o.settings.is_empty() && r.o.settings != selected;
    if names_others && !selected.is_empty() {
        return Err(crate::verbs::refuse(
            &format!(
                "settings the shift {} already uses settings/{selected}.json",
                r.name
            ),
            Some("choose no settings (--settings), or file that shift with Archive first"),
        ));
    }
    Ok(selected)
}

/// The member settings the shift uses: the ones it recorded, or the ones asked for, recorded now.
fn member_settings(r: &Run) -> Result<String, u8> {
    let o = r.o;
    let selected = settings_in_place(r)?;
    if !selected.is_empty() || o.settings.is_empty() {
        return Ok(selected);
    }
    let selection = r.site.path("member-settings").unwrap_or_default();
    if write_line(&selection, &o.settings).is_err() {
        return Err(crate::verbs::refuse(
            &format!("settings could not write {}", selection.display()),
            Some(&crate::verbs::write_again(&r.site)),
        ));
    }
    Ok(o.settings.clone())
}
