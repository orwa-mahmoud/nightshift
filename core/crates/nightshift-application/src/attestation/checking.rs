//! Checking what was signed: each record's signature, its device, and whether it was revoked or disputed.

use std::collections::{BTreeMap, BTreeSet};

use crate::project::site::Site;
use crate::record::attestation::{self as keys, Introduced};
use crate::record::older_records::ShiftAt;
use nightshift_domain::attestation::{
    self as domain, Current, Dispute, Facts, Payload, Role, Signed, Verdict, Verification,
    ACTION_TARGET, DISPUTE,
};
use nightshift_domain::calendar::utc_epoch;
use nightshift_domain::roster::{KeyKind, Roster};
use serde_json::{json, Value};

use super::actions::rules;
use super::devices::read_roster;
use super::{failed, own_names, Context, Done};

/// One action as verification found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub payload: Payload,
    /// The computer it was recorded on; empty when it had no name.
    pub computer: String,
    pub verdict: Verdict,
    pub introduced: Option<Introduced>,
    pub conflicts: Vec<String>,
    /// The rules require a verified signature for it.
    pub required: bool,
    /// When Sign what I do is on, a required action counts only with the person's own key.
    pub person_own: bool,
}

impl Checked {
    /// Whether a rule that requires a verified signature for it is not met.
    #[must_use]
    pub fn breaks_rule(&self) -> bool {
        self.required
            && (!self.person_own
                || self.verdict.verification != Verification::Verified
                || self.verdict.authority.as_ref().is_some_and(|a| !a.held))
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "payload": self.payload.to_json(),
            "computer": self.computer,
            "verification": self.verdict.verification.word(),
            "reason": self.verdict.reason,
            "uncertainTiming": self.verdict.uncertain_timing,
            "authority": self.verdict.authority.as_ref().map(|a| json!({ "held": a.held, "reason": a.reason })),
            "required": self.required,
            "introduced": self.introduced.as_ref().map(|i| json!({ "commit": i.commit, "author": i.author, "pullRequest": i.pull_request })),
            "conflicts": self.conflicts,
        })
    }
}

/// Everything verification found in this clone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub actions: Vec<Checked>,
    /// Streams, lines, entries or records the clone cannot account for.
    pub missing_history: Vec<String>,
}

impl Report {
    #[must_use]
    pub fn to_json(&self, only: Option<&dyn Fn(&Checked) -> bool>) -> Value {
        let actions: Vec<Value> = self
            .actions
            .iter()
            .filter(|c| only.is_none_or(|keep| keep(c)))
            .map(Checked::to_json)
            .collect();
        match only {
            Some(_) => json!({ "actions": actions }),
            None => {
                json!({ "actions": actions, "missingHistory": self.missing_history, "incomplete": true })
            }
        }
    }
}

/// The path an unsigned record line's id is made from: where layout 3 kept the record of the plan
/// or shift `name`, read from the layout table's `key` rows, so the id an entry was first given
/// stays the same in every layout. `None` when the table keeps no such row.
fn record_id_path(site: &Site, key: &str, name: &str) -> Option<String> {
    let path = site
        .table()
        .path_at(nightshift_domain::layout::FIRST_SHIFT_FOLDER_LAYOUT, key)?;
    Some(if path.contains('*') {
        path.replacen('*', name, 1)
    } else {
        format!("{path}/{name}.md")
    })
}

/// One plan record: the plan it is of, its file, and the path the ids of its lines are made from.
struct PlanRecord {
    plan: String,
    file: std::path::PathBuf,
    id_path: String,
}

/// Every plan record of the project: staged, in a waiting plan's folder, in a live shift's and in a
/// filed one's, the filed ones last.
fn plan_records(site: &Site, filed: &[ShiftAt]) -> Vec<PlanRecord> {
    let ns = site.state().root();
    let rel = |p: &std::path::Path| {
        p.strip_prefix(ns)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    };
    let of = |key: &str, plan: String, file: std::path::PathBuf| PlanRecord {
        id_path: record_id_path(site, key, &plan).unwrap_or_else(|| rel(&file)),
        plan,
        file,
    };
    let mut out: Vec<PlanRecord> = site
        .path("plan-records")
        .and_then(|d| crate::system::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .filter_map(|file| {
            Some(PlanRecord {
                plan: file.file_stem()?.to_string_lossy().into_owned(),
                id_path: rel(&file),
                file,
            })
        })
        .collect();
    for plan in crate::planning::plans::waiting(site) {
        if let Some(p) = crate::planning::plans::path_in(site, "plan-history", &plan.key) {
            out.push(of("plan-records", plan.key, p));
        }
    }
    for run in nightshift_domain::layout::shifts(site.state()) {
        if let Some(p) = site.for_shift(&run).path("shift-plan-record") {
            out.push(of("shift-plan-record", run, p));
        }
    }
    out.sort_by(|a, b| (&a.plan, &a.file).cmp(&(&b.plan, &b.file)));
    // Once filed, a record keeps the ids it had live.
    out.extend(filed.iter().filter_map(|s| {
        let file = ns.join(s.plan_record(site)?);
        Some(of("shift-plan-record", s.started_as().to_owned(), file))
    }));
    out
}

/// Whether `name`, which no signature covers, can be what the person who made `p` goes by. It is
/// not when it is somebody else's: the reader's own, or one a key in the roster had by then.
fn can_go_by(name: &str, p: &Payload, roster: &Roster, mine: &BTreeSet<String>) -> bool {
    if mine.contains(name) {
        return mine.contains(&p.actor);
    }
    let made = utc_epoch(&p.at);
    !roster
        .keys
        .iter()
        .any(|k| k.person == name && made.is_none_or(|at| k.added <= at))
}

/// The plan records' action lines no signed action already records: legacy and unsigned work.
///
/// An action is found under the name its person goes by too: a record names them by it while their
/// key keeps the name it was registered under.
fn record_lines(site: &Site, filed: &[ShiftAt], signed: &[(Signed, bool)]) -> Vec<Signed> {
    let id_of = |path: &str, n: usize| {
        let digest = nightshift_domain::digest::sha256_hex(format!("{path}:{n}").as_bytes());
        format!("record-{}", &digest[..16])
    };
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    for record in plan_records(site, filed) {
        let target = format!("plan:{}", record.plan);
        for (n, line) in crate::planning::plan_record::lines(&record.file)
            .into_iter()
            .enumerate()
        {
            let word = crate::planning::plan_record::action_key(&line.action);
            let name = &line.who.person;
            let recorded = signed.iter().any(|(s, _)| {
                let p = &s.payload;
                p.action == word
                    && (p.actor == *name || s.goes_by.as_ref() == Some(name))
                    && p.revision == line.revision
                    && p.targets.contains(&target)
            });
            if recorded {
                continue;
            }
            let mut action_id = id_of(&record.id_path, n);
            if !taken.insert(action_id.clone()) {
                // Another shift of the same name has a line there.
                action_id = id_of(
                    &record.file.strip_prefix(site.state().root()).map_or_else(
                        |_| record.file.display().to_string(),
                        crate::project::paths::shown,
                    ),
                    n,
                );
                taken.insert(action_id.clone());
            }
            let payload = Payload {
                action_id,
                workspace: String::new(),
                targets: vec![target.clone()],
                revision: line.revision,
                at: String::new(),
                actor: line.who.person,
                role: match line.action.as_str() {
                    "approved" => Role::Approved,
                    "proposed" => Role::Proposed,
                    _ => Role::Executed,
                },
                outcome: line.action,
                action: word,
                character: None,
                delegation: None,
                agent: None,
                key_id: None,
            };
            out.push(Signed {
                payload,
                signature: None,
                computer: line.who.computer,
                goes_by: None,
            });
        }
    }
    out
}

fn signature_holds(_ctx: &Context<'_>, roster: &Roster, s: &Signed) -> Done<bool> {
    let (Some(key_id), Some(sig)) = (&s.payload.key_id, &s.signature) else {
        return Ok(false);
    };
    let Some(key) = roster.key(key_id) else {
        return Ok(false);
    };
    keys::verify(
        &key.public_key,
        domain::NAMESPACE,
        s.payload.canonical().as_bytes(),
        sig,
    )
    .map_err(failed)
}

/// The disputes that verified, by the action each names; `judged` says how action `i` stands
/// before any dispute is weighed.
fn disputes(
    actions: &[(Signed, bool)],
    judged: impl Fn(usize) -> Verification,
) -> BTreeMap<String, Vec<Dispute>> {
    let mut out: BTreeMap<String, Vec<Dispute>> = BTreeMap::new();
    for (i, (s, _)) in actions.iter().enumerate() {
        if s.payload.action != DISPUTE || judged(i) != Verification::Verified {
            continue;
        }
        for t in &s.payload.targets {
            if let Some(id) = t.strip_prefix(ACTION_TARGET) {
                out.entry(id.to_owned()).or_default().push(Dispute {
                    by: s.who().to_string(),
                    outcome: s.payload.outcome.clone(),
                });
            }
        }
    }
    out
}

/// Check every action the clone holds against the roster and the person's own trust store.
///
/// # Errors
/// A stream, the roster or the rules cannot be read, or no signature can be checked at all.
pub fn verify(ctx: &Context<'_>) -> Done<Report> {
    let rules = rules(ctx)?;
    let signing_on = super::setting(ctx)?.sign_what_i_do;
    let read = read_roster(ctx)?;
    let mine = own_names(ctx)?;
    let (merged, streams) = keys::actions(ctx.site).map_err(failed)?;
    let mut missing: Vec<String> = merged
        .unreadable
        .iter()
        .map(|at| format!("{at} is not a readable line: an interrupted write or a damaged stream"))
        .collect();
    missing.extend(read.unreadable.iter().map(|at| format!("roster {at}")));
    missing.extend(read.roster.problems.iter().cloned());
    let mut signed: Vec<(Signed, bool)> = Vec::new();
    for event in &merged.events {
        match Signed::from_event(event) {
            Some(Ok(mut s)) => {
                let holds = signature_holds(ctx, &read.roster, &s)?;
                let theirs =
                    |name: &String| holds && can_go_by(name, &s.payload, &read.roster, &mine);
                s.goes_by = s.goes_by.take().filter(theirs);
                signed.push((s, holds));
            }
            Some(Err(why)) => missing.push(format!("action {} does not read: {why}", event.id)),
            None => {}
        }
    }
    let targets = keys::Targets::of(ctx.site);
    let legacy = record_lines(ctx.site, targets.filed(), &signed);
    signed.extend(legacy.into_iter().map(|s| (s, false)));
    let currents: Vec<Current> = signed
        .iter()
        .map(|(s, _)| targets.current(&s.payload.targets, &s.payload.revision))
        .collect();
    let judge = |i: usize, disputes: &[Dispute]| {
        domain::classify(
            &signed[i].0,
            &Facts {
                roster: &read.roster,
                signature_holds: signed[i].1,
                current: &currents[i],
                disputes,
            },
        )
    };
    let disputes = disputes(&signed, |i| judge(i, &[]).verification);
    let all: Vec<&Payload> = signed.iter().map(|(s, _)| &s.payload).collect();
    let conflicts = domain::conflicts(&all);
    let mut introduced: BTreeMap<String, BTreeMap<String, Introduced>> = BTreeMap::new();
    let mut actions = Vec::new();
    for (i, (s, _)) in signed.iter().enumerate() {
        let id = &s.payload.action_id;
        let mut verdict = judge(i, disputes.get(id).map_or(&[], Vec::as_slice));
        if merged.conflicts.contains(id) {
            verdict.verification = Verification::Invalid;
            verdict.reason = format!(
                "two streams hold different actions under the id {id}; the first read is shown"
            );
            verdict.authority = None;
        }
        if let Some(name) = &s.goes_by {
            verdict.reason = format!("{}; their records name them {name}", verdict.reason);
        }
        if let Current::Missing = currents[i] {
            missing.push(format!(
                "{id}: the record {} names is not in this clone",
                s.payload.targets.join(", ")
            ));
        }
        let from = streams.get(id).and_then(|rel| {
            introduced
                .entry(rel.clone())
                .or_insert_with(|| keys::introduced(ctx.site, rel))
                .get(id)
                .cloned()
        });
        let person_own = !signing_on
            || s.payload
                .key_id
                .as_ref()
                .and_then(|kid| read.roster.key(kid))
                .is_some_and(|k| k.kind == KeyKind::Device);
        actions.push(Checked {
            payload: s.payload.clone(),
            computer: s.computer.clone(),
            verdict,
            introduced: from,
            conflicts: conflicts.get(id).cloned().unwrap_or_default(),
            required: rules.require.contains(&s.payload.action),
            person_own,
        });
    }
    Ok(Report {
        actions,
        missing_history: missing,
    })
}

/// Whether a checked action is a claim in `person`'s name that does not verify as theirs.
#[must_use]
pub fn alerts_for(person: &str, c: &Checked) -> bool {
    domain::alerts(person, &c.payload, c.verdict.verification)
}
