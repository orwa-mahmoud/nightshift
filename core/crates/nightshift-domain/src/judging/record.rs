//! What a competition keeps of its judging, as JSON, and reading it back.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::strategy::Strategy;
use super::{
    Authority, Ballot, Candidates, Finding, Judges, Judging, Outcome, Recommended, Revisions,
    Round, Settled, Vote, Without,
};
use crate::json::text_field;

/// Where a ballot says who recorded it, when that is not the Judge.
const CAST_BY: &str = "castBy";

impl Judging {
    /// What the competition keeps: everything the count follows from, and the outcome for whoever
    /// reads the record.
    #[must_use]
    pub fn record(&self) -> Value {
        let judges: Vec<Value> = self
            .judges
            .iter()
            .map(|(number, seat)| json!({ "number": number, "seat": seat }))
            .collect();
        json!({
            "strategy": self.strategy.key(),
            "judges": judges,
            "ownerDecides": self.owner_decides,
            "candidates": candidates_json(&self.candidates),
            "ballots": self.ballots.iter().map(Ballot::to_json).collect::<Vec<_>>(),
            "outcome": self.count().to_json(),
            "asked": self.asked,
            "without": self.without.iter().map(|(judge, w)| json!({
                "judge": judge, "at": w.at, "why": w.why,
            })).collect::<Vec<_>>(),
            "unbuilt": self.unbuilt.iter().map(|(candidate, w)| json!({
                "candidate": candidate, "at": w.at, "why": w.why,
            })).collect::<Vec<_>>(),
            "recommended": self.recommended.as_ref().map(|r| json!({
                "candidate": r.candidate, "with": r.with,
            })),
            "settled": self.settled.as_ref().map(|s| json!({
                "by": s.by.key(), "candidate": s.candidate, "with": s.with,
            })),
        })
    }

    /// The judging a record holds. Its outcome is not read: [`Judging::count`] gives it again.
    ///
    /// # Errors
    /// The field that does not read.
    pub fn from_record(v: &Value) -> Result<Self, String> {
        let strategy = text_field(v, "strategy")?;
        let mut judges = Judges::new();
        for judge in list(v, "judges")? {
            let number = number(judge, "number")?;
            if judges.insert(number, text_field(judge, "seat")?).is_some() {
                return Err(format!("judges names Judge {number} twice"));
            }
        }
        Ok(Self {
            strategy: Strategy::from_key(&strategy)
                .ok_or_else(|| format!("strategy names no judging strategy: {strategy:?}"))?,
            judges,
            owner_decides: v
                .get("ownerDecides")
                .and_then(Value::as_bool)
                .ok_or("ownerDecides must be true or false")?,
            candidates: candidates_from(v, "candidates")?,
            ballots: list(v, "ballots")?
                .iter()
                .enumerate()
                .map(|(n, b)| Ballot::from_json(b).map_err(|e| format!("ballot {}: {e}", n + 1)))
                .collect::<Result<_, _>>()?,
            asked: v
                .get("asked")
                .map_or(Ok(Vec::new()), |_| numbers(v, "asked"))?
                .into_iter()
                .collect(),
            without: gone_on_without(v, "without", "judge")?,
            unbuilt: gone_on_without(v, "unbuilt", "candidate")?,
            recommended: v
                .get("recommended")
                .filter(|r| !r.is_null())
                .map(|r| {
                    Ok::<_, String>(Recommended {
                        candidate: number(r, "candidate")?,
                        with: numbers(r, "with")?,
                    })
                })
                .transpose()?,
            settled: v
                .get("settled")
                .filter(|s| !s.is_null())
                .map(Settled::from_json)
                .transpose()?,
        })
    }
}

/// The decisions to go on without somebody in the field `key`, each by its `of`; none in a record
/// that has no such field.
fn gone_on_without(v: &Value, key: &str, of: &str) -> Result<BTreeMap<usize, Without>, String> {
    if v.get(key).is_none() {
        return Ok(BTreeMap::new());
    }
    list(v, key)?
        .iter()
        .map(|w| {
            let decided = Without {
                at: text_field(w, "at")?,
                why: text_field(w, "why")?,
            };
            Ok((number(w, of)?, decided))
        })
        .collect()
}

impl Settled {
    fn from_json(v: &Value) -> Result<Self, String> {
        let by = text_field(v, "by")?;
        Ok(Self {
            by: Authority::from_key(&by).ok_or_else(|| format!("by names nobody: {by:?}"))?,
            candidate: number(v, "candidate")?,
            with: numbers(v, "with")?,
        })
    }
}

impl Ballot {
    /// The ballot as a record holds it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let (field, vote) = match &self.vote {
            Vote::Single(choice) => ("choice", json!(choice)),
            Vote::Ranking(order) => ("ranking", json!(order)),
        };
        let mut out = json!({
            "judge": self.judge,
            "examined": candidates_json(&self.examined),
            field: vote,
            "at": self.at,
            "why": self.why,
        });
        if self.by_coordinator {
            out[CAST_BY] = json!(Authority::Coordinator.key());
        }
        out
    }

    /// The ballot a record or a Judge's answer holds.
    ///
    /// # Errors
    /// The field that does not read.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let vote = match (v.get("choice"), v.get("ranking")) {
            (Some(_), None) => Vote::Single(number(v, "choice")?),
            (None, Some(_)) => Vote::Ranking(numbers(v, "ranking")?),
            _ => return Err("a ballot has either a choice or a ranking".to_owned()),
        };
        Ok(Self {
            judge: number(v, "judge")?,
            examined: candidates_from(v, "examined")?,
            vote,
            at: text_field(v, "at")?,
            why: text_field(v, "why")?,
            by_coordinator: v.get(CAST_BY).and_then(Value::as_str)
                == Some(Authority::Coordinator.key()),
        })
    }
}

impl Outcome {
    /// The outcome as a record and the app hold it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let (winner, tied) = match &self.finding {
            Finding::Won(winner) => (Some(*winner), &[][..]),
            Finding::TiedLast(tied) => (None, &tied[..]),
            Finding::NoMajority | Finding::NoValidBallots | Finding::NotPutToVote => {
                (None, &[][..])
            }
        };
        let set_aside: Vec<Value> = self
            .set_aside
            .iter()
            .map(|s| {
                json!({
                    "ballot": s.ballot,
                    "judge": s.judge,
                    "reason": s.reason.key(),
                    "candidates": s.reason.candidates(),
                })
            })
            .collect();
        json!({
            "finding": self.finding.key(),
            "winner": winner,
            "tied": tied,
            "authority": self.authority.key(),
            "needed": self.needed,
            "rounds": self.rounds.iter().map(Round::to_json).collect::<Vec<_>>(),
            "missing": self.missing,
            "setAside": set_aside,
        })
    }
}

impl Round {
    fn to_json(&self) -> Value {
        let totals: Vec<Value> = self
            .totals
            .iter()
            .map(|(candidate, votes)| json!({ "candidate": candidate, "votes": votes }))
            .collect();
        let transfers: Vec<Value> = self
            .transfers
            .iter()
            .map(|t| json!({ "judge": t.judge, "to": t.to }))
            .collect();
        json!({ "totals": totals, "eliminated": self.eliminated, "transfers": transfers })
    }
}

fn candidates_json(candidates: &Candidates) -> Value {
    candidates
        .iter()
        .map(|(number, revisions)| {
            let revisions: Map<String, Value> = revisions
                .iter()
                .map(|(place, revision)| (place.clone(), json!(revision)))
                .collect();
            json!({ "number": number, "revisions": revisions })
        })
        .collect()
}

fn candidates_from(v: &Value, field: &str) -> Result<Candidates, String> {
    let mut out = Candidates::new();
    for candidate in list(v, field)? {
        let number = number(candidate, "number")?;
        let revisions = candidate
            .get("revisions")
            .and_then(Value::as_object)
            .and_then(|all| {
                all.iter()
                    .map(|(place, revision)| Some((place.clone(), revision.as_str()?.to_owned())))
                    .collect::<Option<Revisions>>()
            })
            .ok_or_else(|| {
                format!("{field}: candidate {number} must give its revisions as text")
            })?;
        if out.insert(number, revisions).is_some() {
            return Err(format!("{field} names candidate {number} twice"));
        }
    }
    Ok(out)
}

fn list<'a>(v: &'a Value, field: &str) -> Result<&'a Vec<Value>, String> {
    v.get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{field} must be a list"))
}

fn whole(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

fn number(v: &Value, field: &str) -> Result<usize, String> {
    v.get(field)
        .and_then(whole)
        .ok_or_else(|| format!("{field} must be a whole number"))
}

fn numbers(v: &Value, field: &str) -> Result<Vec<usize>, String> {
    list(v, field)?
        .iter()
        .map(|n| whole(n).ok_or_else(|| format!("{field} must list whole numbers")))
        .collect()
}
