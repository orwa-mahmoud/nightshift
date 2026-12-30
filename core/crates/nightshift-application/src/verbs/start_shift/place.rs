//! The plan as the shift's punch list, with rules and an end of its own.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::checkout::work_target;
use crate::filing::archive;
use crate::planning::plan_choice;
use crate::project::scaffold;
use crate::project::state_dir::is_plain_file;
use crate::record::shared_text;
use crate::record::trail;
use crate::shift::deadline;
use crate::shift::deadline::Ask;
use crate::shift::fence;
use crate::shift::shifts;
use crate::system::clock;
use nightshift_domain::layout::SHIFTS_FOLDER;
use nightshift_domain::naming::slug;
use nightshift_domain::plan::owner_template;
use nightshift_domain::punch::shift_name;
use nightshift_domain::shift_choices::Choices;

use super::{ok, Opts, Run};

/// The plan's punch list in the shift, the scaffold, and the shift's own worktree rule.
pub(super) fn place(r: &Run) -> Result<(), u8> {
    place_punch_list(r)?;
    if let Err((_, message)) = scaffold::scaffold(&r.site, &[]) {
        let last = message.lines().last().unwrap_or("").to_owned();
        return Err(crate::verbs::refuse(
            &format!("scaffold {last}"),
            Some(&crate::verbs::write_again(&r.site)),
        ));
    }
    let text = r
        .site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .unwrap_or_default();
    own_rules(r, &text)
}

/// The shift's folder inside the records, as the layout names it.
fn run_rel(r: &Run) -> String {
    nightshift_domain::layout::shift_dir(r.site.state(), &r.name)
        .unwrap_or_else(|| format!("{SHIFTS_FOLDER}/{}", r.name))
}

/// The plan as the shift's own punch list reads it, with the shift's own paths.
fn rendered(r: &Run, from: &Path) -> String {
    let ws = archive::written_home(&r.site, "punch-list");
    let rel = run_rel(r);
    let records = archive::written_records(&r.site, &ws);
    let folder = format!("{records}/{rel}");
    let text = owner_template(&r.snapshot, &ws, &records, Some(&folder));
    let text = trail::moved(&r.site, &text, from, &r.ns().join(&rel));
    match r.site.path("punch-list") {
        Some(list) => shared_text::kept(&r.site, &list, &text),
        None => text,
    }
}

/// Activates the plan that moved into the shift as its punch list, in place. A shift that already
/// holds its list keeps it as it is; another plan's punch list is refused.
fn place_punch_list(r: &Run) -> Result<(), u8> {
    let punch = r.site.path("punch-list").unwrap_or_default();
    let name = r.site.name("punch-list");
    if let Some(from) = &r.moved_from {
        let active = rendered(r, from);
        if active != r.snapshot {
            crate::shift::punch_file::change(&punch, &r.snapshot, &active).map_err(|e| {
                crate::verbs::refuse(
                    &format!("punch-list could not write {name}: {e}"),
                    Some(&crate::verbs::write_again(&r.site)),
                )
            })?;
        }
        // A plan written by hand starts with its items' names and links in order.
        if let Err(e) = crate::shift::punch_file::tidy(&punch) {
            eprintln!(
                "start-shift: the links between the items were not written; run ns pages: {e}"
            );
        }
        ok(&format!("punch-list the plan is active as {name}"));
        return Ok(());
    }
    list_in_place(r)?;
    ok(&format!("punch-list {name} holds the plan"));
    Ok(())
}

/// Refuses a shift whose punch list cannot be read or is not this plan's. It only reads. Where a
/// waiting plan is placed, that is a shift folder that holds another plan's list. A paused shift
/// takes its key from its own list's title, so for one it refuses only a list that cannot be read or
/// is not a plain file.
pub(super) fn list_in_place(r: &Run) -> Result<(), u8> {
    let punch = r.site.path("punch-list").unwrap_or_default();
    if let Some(damage) = crate::shift::punch_file::unread(&punch) {
        return Err(crate::verbs::refuse(
            &format!(
                "punch-list {} cannot be read: {}",
                r.site.name("punch-list"),
                damage.why
            ),
            Some(damage.repair),
        ));
    }
    let held = crate::shift::punch_file::read(&punch).unwrap_or_default();
    if is_plain_file(&punch) && slug(&shift_name(&held)) == r.key {
        return Ok(());
    }
    Err(crate::verbs::refuse(
        &format!("shift {} already holds another punch list", r.name),
        Some("pick another plan name, or file that shift with Archive first"),
    ))
}

/// Gives the shift its own rules: the plan's own rules file, which moved into the shift with it,
/// with what a plan written earlier says in lines of its own and, in repository mode, a worktree of
/// its own. A shift that goes on keeps its rules as they are. A length the plan chose becomes the
/// shift's deadline.
fn own_rules(r: &Run, text: &str) -> Result<(), u8> {
    let rules_rel = r
        .site
        .table()
        .path_at(nightshift_domain::layout::LAYOUT_VERSION, "rules")
        .map(str::to_owned);
    let Some(rules_rel) = rules_rel else {
        return Err(crate::verbs::refuse(
            "rules this layout names no rules file",
            Some("run ns doctor, then run this again"),
        ));
    };
    let run_rules = r.ns().join(run_rel(r)).join(rules_rel);
    let held = plan_choice::read_rules(&run_rules).map_err(|why| {
        crate::verbs::refuse(
            &format!("rules {why}"),
            Some("fix the file, then run this again"),
        )
    })?;
    let choices = Choices::from_rules(&held).or(Choices::of(text));
    if let Some(hours) = r.plans_hours(&choices) {
        give_deadline(r, hours)?;
    }
    if shifts::keeps_its_rules(&r.site, &r.name, &run_rules) {
        return Ok(());
    }
    let mut rules = serde_json::Map::new();
    if let Some(isolation) = work_target::moved_plan_isolation(&r.site) {
        rules.insert(
            "shift".to_owned(),
            serde_json::json!({ "isolation": isolation }),
        );
    }
    choices.into_rules(&mut rules);
    // What the plan's own file says stands over what is worked out here.
    for (block, said) in &held {
        match (
            rules
                .get_mut(block)
                .and_then(serde_json::Value::as_object_mut),
            said,
        ) {
            (Some(worked), serde_json::Value::Object(said)) => worked.extend(said.clone()),
            _ => {
                rules.insert(block.clone(), said.clone());
            }
        }
    }
    if rules == held {
        return Ok(());
    }
    plan_choice::write_rules(&run_rules, &rules).map_err(|e| {
        crate::verbs::refuse(
            &format!("rules could not write {}: {e}", run_rules.display()),
            Some(&crate::verbs::write_again(&r.site)),
        )
    })
}

/// Sets the shift's quitting time `hours` from now, unless it already has one.
fn give_deadline(r: &Run, hours: u64) -> Result<(), u8> {
    let Some(file) = r.site.path("deadline") else {
        return Ok(());
    };
    if file.is_named() && !fence::deadline_passed(&r.site) {
        return Ok(());
    }
    let until = crate::system::clock::epoch_now()
        + i64::try_from(hours.saturating_mul(3600)).unwrap_or(i64::MAX);
    let made = file.parent().map_or(Ok(()), fs::create_dir_all);
    made.and_then(|()| crate::system::write::replace(&file, &format!("{until}\n")))
        .map_err(|e| {
            crate::verbs::refuse(
                &format!("deadline could not write {}: {e}", file.display()),
                Some(&crate::verbs::write_again(&r.site)),
            )
        })?;
    ok(&format!("length the plan ends this shift after {hours}h"));
    Ok(())
}

/// When the shift is to end, as its owner says now: whole hours from this moment, or a time still
/// to come.
pub(super) fn until(o: &Opts) -> Result<Option<i64>, u8> {
    let now = clock::epoch_now();
    let to = match &o.length {
        None => return Ok(None),
        Some(Ask::Hours(n)) => n.checked_mul(3600).and_then(|s| now.checked_add(s)),
        Some(Ask::Until(at)) => Some(*at),
    };
    to.filter(|at| *at > now).map(Some).ok_or_else(|| {
        crate::verbs::refuse(
            "length the shift cannot end at that time",
            Some("name a time still to come"),
        )
    })
}

/// Gives the shift the end its owner named, in place of any it had.
pub(super) fn lasts(r: &Run, until: Option<i64>) -> Result<(), u8> {
    let Some(at) = until else {
        return Ok(());
    };
    deadline::give(&r.site, at).map_err(|why| {
        crate::verbs::refuse(
            &format!("length {why}"),
            Some(&crate::verbs::write_again(&r.site)),
        )
    })
}
