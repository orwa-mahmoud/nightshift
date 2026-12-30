//! What keeps a retention candidate: the fixed protections, the records that still need it, and the standing each candidate is judged to have.

use crate::system::fs;
use std::collections::BTreeSet;

use super::records::{records, target_records, Action, Records};
use nightshift_domain::attestation::{ACTION_TARGET, DISPUTE};
use nightshift_domain::delivery;
use nightshift_domain::retention::Category;

use super::expiry::{condensed_expiry, condensed_folder, raw_expiry, summary_of, Basis, Expiry};
use super::settings::Settings;
use super::units::{filed_paths, index_names, inside, rel_of, Unit};
use super::{expiries, live_folders, matching, shift_open_work, Judged, Standing, Why};
use crate::project::site::Site;
use crate::record::said::{said, Said};

/// The completed items the delivery summary of the filed shift `u` leaves out, by number and title.
/// None for a shift that was never condensed, so has no summary.
fn left_out(site: &Site, u: &Unit) -> Vec<String> {
    let Some(file) = summary_of(u) else {
        return Vec::new();
    };
    // A summary that cannot be read covers nothing.
    let summary = fs::read_to_string(&file).unwrap_or_else(|e| {
        eprintln!("retain-history: {} cannot be read: {e}", file.display());
        String::new()
    });
    let done: Vec<(String, String)> = filed_paths(site, &u.path, "punch-list")
        .iter()
        .filter_map(|list| {
            crate::shift::punch_file::shown_if_there(list).unwrap_or_else(|e| {
                eprintln!("retain-history: {} cannot be read: {e}", list.display());
                None
            })
        })
        .flat_map(|text| delivery::completed(&text))
        .collect();
    delivery::parse(&summary).coverage(Some(&done)).missing
}

/// What keeps one item by itself, beside the filings cut short, the folders live shifts file into
/// and the key roster.
fn fixed(
    site: &Site,
    pins: &[String],
    u: &Unit,
    (journals, live, roster): (
        &[crate::filing::archive_journal::Journal],
        &[(String, String)],
        Option<&str>,
    ),
) -> Option<(Why, Said)> {
    if u.category == Category::FiledShifts && shift_open_work(site, &u.path) {
        return Some((Why::Active, said!("keptOpenWork", "it holds open work")));
    }
    if let Some((_, run)) = live.iter().find(|(f, _)| *f == u.rel) {
        return Some((
            Why::Active,
            said!(
                "keptLiveShift",
                "the shift {shift} is still live and files into it",
                shift = run
            ),
        ));
    }
    if let Some(j) = journals
        .iter()
        .find(|j| !j.dest.is_empty() && (u.holds(&j.dest) || inside(&j.dest, &u.rel)))
    {
        let unfinished = if j.run.is_empty() {
            said!(
                "keptUnfinishedArchive",
                "an archive of the shift into it was started and did not finish; ns repair archive needs it"
            )
        } else {
            said!(
                "keptUnfinishedArchiveOf",
                "an archive of {shift} into it was started and did not finish; ns repair archive needs it",
                shift = j.run
            )
        };
        return Some((Why::RecoveryCritical, unfinished));
    }
    if roster.is_some_and(|r| u.holds(r) || inside(&u.rel, r)) {
        return Some((Why::Signed, said!("keptRoster", "it holds the key roster")));
    }
    if u.category == Category::FiledShifts {
        let missing = left_out(site, u);
        if !missing.is_empty() {
            return Some((
                Why::NotCovered,
                said!(
                    "keptNotCovered",
                    "its delivery summary leaves out completed items: {items}",
                    items = missing.join("; ")
                ),
            ));
        }
    }
    matching(pins, u).map(|p| {
        (
            Why::Pinned,
            said!("keptPinned", "the pin {pin} keeps it", pin = p),
        )
    })
}

/// What keeps each item whatever the policies say: open work, a live shift, an interrupted
/// archive, the key roster, a delivery summary that leaves out completed items, a pin. A part of a
/// filed shift that is active, needed for recovery or not covered is so with it.
fn fixed_protections(site: &Site, settings: &Settings, units: &[Unit]) -> Vec<Option<(Why, Said)>> {
    let journals = crate::filing::archive_journal::all(site);
    let live = live_folders(site);
    let roster = site
        .path("roster")
        .and_then(|p| rel_of(site.state().root(), &p));
    let mut protected: Vec<Option<(Why, Said)>> = units
        .iter()
        .map(|u| {
            fixed(
                site,
                &settings.pin,
                u,
                (&journals, &live, roster.as_deref()),
            )
        })
        .collect();
    for i in 0..units.len() {
        let Some(shift) = &units[i].shift else {
            continue;
        };
        let held = units
            .iter()
            .position(|u| u.rel == *shift)
            .and_then(|s| protected[s].clone())
            .filter(|(w, _)| matches!(w, Why::Active | Why::RecoveryCritical | Why::NotCovered));
        if let Some((why, detail)) = held {
            protected[i].get_or_insert((
                why,
                said!(
                    "keptWithShift",
                    "its filed shift {shift}: {why}",
                    shift = shift,
                    why = detail
                ),
            ));
        }
    }
    protected
}

/// Why a kept record still needs `u`, with everything `gone` names going: a link from a kept
/// record, a signed action that verifies only with it, a dispute.
fn needed(
    u: &Unit,
    recs: &Records,
    disputed: &BTreeSet<String>,
    gone: &dyn Fn(&str) -> bool,
) -> Option<(Why, Said)> {
    if let Some((from, _, _)) = recs
        .links
        .iter()
        .find(|(from, to, index)| !index && u.holds(to) && !u.holds(from) && !gone(from))
    {
        return Some((
            Why::Referenced,
            said!(
                "keptLinked",
                "the kept record {record} links to it",
                record = from
            ),
        ));
    }
    recs.actions.iter().find_map(|a| {
        let records: Vec<String> = a
            .targets
            .iter()
            .flat_map(|t| target_records(t, recs))
            .collect();
        dispute_need(u, a, (recs, disputed), &records, gone)
            .or_else(|| signed_need(u, a, &records, gone))
    })
}

/// Why a dispute keeps `u`: it holds a disputed action, or the dispute of a kept action, or a
/// record a kept disputed action names. `records` are the records `a` acts on.
fn dispute_need(
    u: &Unit,
    a: &Action,
    (recs, disputed): (&Records, &BTreeSet<String>),
    records: &[String],
    gone: &dyn Fn(&str) -> bool,
) -> Option<(Why, Said)> {
    let in_here = u.holds(&a.stream);
    if in_here && disputed.contains(&a.id) {
        return Some((
            Why::Disputed,
            said!(
                "keptDisputed",
                "its action {action} is disputed",
                action = a.id
            ),
        ));
    }
    let disputes_kept = a.verb == DISPUTE
        && a.targets
            .iter()
            .filter_map(|t| t.strip_prefix(ACTION_TARGET))
            .any(|id| recs.actions.iter().any(|b| b.id == id && !gone(&b.stream)));
    if in_here && disputes_kept {
        return Some((
            Why::Disputed,
            said!(
                "keptDispute",
                "it holds the dispute {action} of a kept action",
                action = a.id
            ),
        ));
    }
    let names_here = records.iter().any(|r| u.holds(r));
    (!gone(&a.stream) && names_here && disputed.contains(&a.id)).then(|| {
        (
            Why::Disputed,
            said!(
                "keptDisputeNames",
                "the disputed action {action} names a record in it",
                action = a.id
            ),
        )
    })
}

/// Why a signed action keeps `u`: it holds one on a kept record, which needs it to verify, or a
/// kept one acted on a record in it. `records` are the records `a` acts on.
fn signed_need(
    u: &Unit,
    a: &Action,
    records: &[String],
    gone: &dyn Fn(&str) -> bool,
) -> Option<(Why, Said)> {
    if !a.signed {
        return None;
    }
    if u.holds(&a.stream) && records.iter().any(|r| !gone(r)) {
        return Some((
            Why::Signed,
            said!(
                "keptSigned",
                "it holds the signed {verb} {action} on a kept record, which needs it to verify",
                verb = a.verb,
                action = a.id
            ),
        ));
    }
    (!gone(&a.stream) && records.iter().any(|r| u.holds(r))).then(|| {
        (
            Why::Signed,
            said!(
                "keptSignedBy",
                "the kept signed {verb} {action} acted on a record in it",
                verb = a.verb,
                action = a.id
            ),
        )
    })
}

/// Judge every item: exclusions first, then the policies; then pins and protections, and the
/// references and signed actions that keep what a kept record needs, again until nothing moves.
/// Only items `considered` accepts may become candidates: every eligible one for a preview, the
/// approved ones for an apply.
pub(super) fn judge(
    site: &Site,
    settings: &Settings,
    units: Vec<Unit>,
    (basis, considered): (Basis, &dyn Fn(&Unit) -> bool),
) -> Vec<Judged> {
    let mut recs = records(site, &index_names(site));
    if basis == Basis::Raw || basis == Basis::Logs {
        // A record keeps its words when what it links to as evidence or as a log goes, so a link keeps none.
        for (_, _, index) in &mut recs.links {
            *index = true;
        }
    }
    if basis == Basis::Condensed {
        // The condensed history stands for the originals it links to, so it keeps none of them.
        let condensed = crate::filing::archive::root(site)
            .and_then(|root| rel_of(site.state().root(), &condensed_folder(&root)));
        for (from, _, index) in &mut recs.links {
            *index |= condensed.as_deref().is_some_and(|dir| inside(dir, from));
        }
    }
    let excluded: Vec<Option<String>> = units
        .iter()
        .map(|u| matching(&settings.exclude, u))
        .collect();
    let expiry = match basis {
        Basis::Policies => expiries(settings, &units, &excluded),
        Basis::Condensed => units.iter().map(|u| condensed_expiry(site, u)).collect(),
        Basis::Raw => units.iter().map(|u| raw_expiry(site, u)).collect(),
        Basis::Logs => units
            .iter()
            .map(|u| {
                (u.category == Category::RuntimeLogs)
                    .then(|| raw_expiry(site, u))
                    .flatten()
            })
            .collect(),
    };
    let mut protected = fixed_protections(site, settings, &units);
    let eligible: Vec<bool> = (0..units.len())
        .map(|i| expiry[i].is_some() && considered(&units[i]))
        .collect();
    protect_needed(&units, &eligible, &recs, &mut protected);
    let going: Vec<String> = (0..units.len())
        .filter(|&i| eligible[i] && protected[i].is_none() && units[i].shift.is_none())
        .map(|i| units[i].rel.clone())
        .collect();
    units
        .into_iter()
        .enumerate()
        .map(|(i, unit)| {
            let standing = if let Some(p) = &excluded[i] {
                Standing::Excluded(p.clone())
            } else if let Some(shift) = unit.shift.as_ref().filter(|s| going.contains(s)) {
                Standing::GoesWith(shift.clone())
            } else if !eligible[i] {
                Standing::Kept
            } else {
                judged_standing(expiry[i].clone().unwrap_or_default(), protected[i].clone())
            };
            let dependencies = dependencies_of(&unit, &recs);
            Judged {
                unit,
                standing,
                dependencies,
            }
        })
        .collect()
}

/// Each eligible unit a kept record still needs, protected, again until nothing moves.
fn protect_needed(
    units: &[Unit],
    eligible: &[bool],
    recs: &Records,
    protected: &mut [Option<(Why, Said)>],
) {
    let disputed: BTreeSet<String> = recs
        .actions
        .iter()
        .filter(|a| a.verb == DISPUTE)
        .flat_map(|a| {
            a.targets
                .iter()
                .filter_map(|t| t.strip_prefix(ACTION_TARGET))
        })
        .map(str::to_owned)
        .collect();
    loop {
        let going: Vec<&Unit> = (0..units.len())
            .filter(|&i| eligible[i] && protected[i].is_none())
            .map(|i| &units[i])
            .collect();
        let gone = |rel: &str| going.iter().any(|g| g.holds(rel));
        let moved: Vec<(usize, (Why, Said))> = (0..units.len())
            .filter(|&i| eligible[i] && protected[i].is_none())
            .filter_map(|i| needed(&units[i], recs, &disputed, &gone).map(|w| (i, w)))
            .collect();
        if moved.is_empty() {
            return;
        }
        for (i, w) in moved {
            protected[i] = Some(w);
        }
    }
}

/// An eligible unit's standing: protected for the reason it is kept, else a candidate.
fn judged_standing(e: Expiry, protected: Option<(Why, Said)>) -> Standing {
    match protected {
        Some((why, detail)) => Standing::Protected {
            why,
            detail,
            rules: e.rules,
        },
        None => Standing::Candidate {
            rules: e.rules,
            reasons: e.reasons,
        },
    }
}

/// The records that link to `unit` from outside it, sorted, each once.
fn dependencies_of(unit: &Unit, recs: &Records) -> Vec<String> {
    let mut dependencies: Vec<String> = recs
        .links
        .iter()
        .filter(|(from, to, _)| unit.holds(to) && !unit.holds(from))
        .map(|(from, _, _)| from.clone())
        .collect();
    dependencies.sort();
    dependencies.dedup();
    dependencies
}
