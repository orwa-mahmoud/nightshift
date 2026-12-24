//! Changing what Git shares, and taking unshared records out of the index.

use std::collections::BTreeSet;

use nightshift_domain::sharing;
use nightshift_domain::sharing::{Category, Choice, Choices};
use nightshift_infra::shared_records;
use nightshift_infra::shared_records::Holding;
use nightshift_infra::sharing as git_sharing;
use serde_json::{json, Value};

use super::instructions::{keep_accepted, own_instructions};
use super::state::{hidden, naming, Project};

/// The first rules of a records folder, over what its ignore file says already: everything is private
/// but the kinds of record Git sees now, which `choices` then share.
fn first_rules(p: &Project, own: &str, seen: &BTreeSet<String>, choices: &mut Choices) -> String {
    for category in Category::ALL.into_iter().filter(|c| p.sees(*c, seen)) {
        choices.categories.entry(category).or_insert(Choice::Shared);
    }
    let gap = if own.is_empty() { "" } else { "\n" };
    format!("{}{gap}{own}", sharing::PRIVATE)
}

/// Writes the records' ignore rules, and what sharing needs besides; the tracked records those rules
/// keep out.
fn write_rules(p: &Project, ignore: &str, shares: bool) -> Result<Vec<String>, String> {
    let records = p.site.state().root();
    if p.repo.backup {
        return Err(format!(
            "{} keeps a repository of its own with no remote, a private backup the project's Git cannot see into; nothing was changed",
            records.display()
        ));
    }
    git_sharing::write_ignore(records, ignore)?;
    if shares {
        git_sharing::write_merges(records)?;
        git_sharing::shown_again(&p.repo)?;
    }
    Ok(git_sharing::tracked_ignored(&p.repo)?.into_iter().collect())
}

/// What setting `asked` would do, or did with `apply`, as the contract's `SharingChangeAnswer`.
///
/// # Errors
/// A target or choice that does not read, a state folder that keeps a private backup, or Git or the
/// ignore file that cannot be read or written.
pub(in crate::verbs) fn change(
    p: &Project,
    asked: &[(String, String)],
    apply: bool,
) -> Result<Value, String> {
    let (mut text, mut choices, before_block) = p.choices()?;
    let before = p.ignored_now()?;
    let first = !p.repo.has_rules() || git_sharing::is_open(&p.repo)?;
    if first {
        text = first_rules(p, &text, &before, &mut choices);
    }
    let records = p.site.records_name();
    for (target, choice) in asked {
        choices.set(p.site.below_records(target), choice, &records)?;
    }
    let targets = p.targets(&choices);
    let shares = targets.iter().any(|t| t.choice == Choice::Shared);
    let repo = if shares {
        p.repo.opened()
    } else {
        p.repo.clone()
    };
    let after_block = p.block(&repo, &text, &choices)?;
    let after_text = sharing::with_block(&text, &after_block);
    let after = p.ignored_in(&repo, &after_text)?;
    let tracked = git_sharing::tracked(&p.repo)?;
    let files = &p.tree.files;
    let sharing_now: Vec<&String> = files
        .iter()
        .filter(|f| hidden(&before, f) && !hidden(&after, f))
        .collect();
    let keeping: Vec<&String> = files
        .iter()
        .filter(|f| !hidden(&before, f) && hidden(&after, f))
        .collect();
    let still_tracked: Vec<&String> = keeping
        .iter()
        .copied()
        .filter(|f| tracked.contains(*f))
        .collect();
    let seen: Vec<&String> = files.iter().filter(|f| !hidden(&after, f)).collect();
    let sensitive: Vec<Value> = seen
        .iter()
        .filter_map(|f| {
            p.sensitive(f)
                .map(|k| json!({ "path": f, "kind": k.word() }))
        })
        .collect();
    let mut unshareable = p.wanted_by(&targets);
    unshareable.retain(|rel| hidden(&after, rel));
    let left_out = if unshareable.is_empty() {
        None
    } else {
        git_sharing::left_out_by(&p.repo)?
    };
    let named = shared_records::holding(&p.site, seen)?;
    let unexpected = if apply {
        write_rules(p, &after_text, shares)?
    } else {
        Vec::new()
    };
    Ok(json!({
        "managedBefore": before_block,
        "managedAfter": after_block,
        "sharing": sharing_now,
        "keeping": keeping,
        "stillTracked": still_tracked,
        "unexpected": unexpected,
        "unshareable": unshareable,
        "leftOutBy": left_out.map(|by| json!({ "file": by.file, "line": by.line })),
        "sensitive": sensitive,
        "naming": naming(&named),
        "applied": apply,
    }))
}

/// What writing the records `asked` names (files, or folders for all they hold) without this
/// computer's paths and conversation ids would do, or did with `apply`, as the contract's
/// `CleaningAnswer`. A record of a named folder that is not to be written again is left.
///
/// # Errors
/// A path named that is not a record, or one that is not to be written again; or a record that
/// cannot be read or written.
pub(in crate::verbs) fn clean(p: &Project, asked: &[String], apply: bool) -> Result<Value, String> {
    let mut files: BTreeSet<&String> = BTreeSet::new();
    let mut alone: BTreeSet<String> = BTreeSet::new();
    for raw in asked {
        let rel = p.typed(raw)?;
        let below = format!("{rel}/");
        let found = p
            .tree
            .files
            .iter()
            .filter(|f| **f == rel || f.starts_with(&below));
        let before = files.len();
        files.extend(found);
        if files.len() == before && !p.tree.files.contains(&rel) && !p.is_dir(&rel) {
            return Err(format!(
                "{rel} is not a file or folder in {}/",
                p.site.records_name()
            ));
        }
        alone.insert(rel);
    }
    let (left, cleaning): (Vec<Holding>, Vec<Holding>) = shared_records::holding(&p.site, files)?
        .into_iter()
        .partition(|f| f.fixed.is_some() && !alone.contains(&f.path));
    shared_records::check(&cleaning)?;
    if apply {
        let accepted = own_instructions(p)?;
        shared_records::clean(&p.site, &cleaning)?;
        keep_accepted(p, accepted)?;
    }
    Ok(json!({ "cleaning": naming(&cleaning), "left": naming(&left), "applied": apply }))
}
