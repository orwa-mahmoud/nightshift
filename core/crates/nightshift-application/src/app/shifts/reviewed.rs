//! What was judged of a shift's items: competitions between candidates, and the owner's reviews.

use std::path::Path;

use super::Shift;
use crate::app::records::{in_folder, layout, relative, RecordError};

/// The Builder of one candidate, or one Judge, as the shift's page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Competitor {
    pub number: usize,
    /// Who works it: the seat its records hold, else the one the item names.
    pub seat: String,
    /// `waiting` until it started, then `running`, `ended` or `stopped`.
    pub state: String,
    pub agent: Option<String>,
    pub branch: String,
    pub commits: String,
    /// Its own account, relative to the project, when it wrote one.
    pub account: Option<String>,
}

/// An item's competition: what it asks for, how each candidate stands, and every verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemCompetition {
    pub item_id: String,
    pub plan: nightshift_domain::competition::Plan,
    pub candidates: Vec<Competitor>,
    pub judges: Vec<Competitor>,
    pub verdicts: Vec<nightshift_domain::competition::Verdict>,
    /// The Judges' ballots and their count; `None` while no Judge was asked.
    pub judging: Option<nightshift_domain::judging::Judging>,
}

/// The competition of every item of the shift that has one. A candidate whose agent is gone shows
/// as the record kept it.
///
/// # Errors
/// The layout keeps no receipts folder.
pub fn competitions(project: &Path, shift: &Shift) -> Result<Vec<ItemCompetition>, RecordError> {
    use nightshift_infra::competition as on_disk;
    let folder = in_folder(&layout()?, &shift.dir, "receipts")?;
    // A filed shift has no live agents to read; its record says how each candidate ended.
    let site = shift
        .archive
        .is_none()
        .then(|| nightshift_infra::site::Site::open(project, Some(shift.live_name.clone())).ok())
        .flatten();
    Ok(shift
        .items
        .iter()
        .filter_map(|item| {
            let plan = item.competition.clone()?;
            let base = item.receipt_id.clone().or_else(|| {
                site.as_ref().map(|s| {
                    nightshift_infra::receipts::base(
                        s,
                        &format!("{}. {}", item.number, item.title),
                        Some(&item.id),
                    )
                })
            });
            let record = base
                .as_ref()
                .map_or_default(|b| on_disk::load(&folder.join(b).join(on_disk::FILE)));
            let live = |judges: bool| {
                site.as_ref()
                    .map_or_default(|s| on_disk::agents(s, &shift.live_name, &item.id, judges))
            };
            let now = live(false);
            let candidates = (1..=plan.count)
                .map(|n| {
                    let kept = record.candidates.iter().find(|l| l.number == n);
                    let account = base
                        .as_ref()
                        .map(|b| {
                            folder
                                .join(b)
                                .join(on_disk::account_name(u32::try_from(n).unwrap_or(0)))
                        })
                        .filter(|f| f.is_file())
                        .map(|f| relative(project, &f));
                    match (now.iter().find(|l| l.number as usize == n), kept) {
                        (Some(l), _) => Competitor {
                            number: n,
                            seat: l.seat.clone(),
                            state: l.state.word().to_owned(),
                            agent: Some(l.agent.clone()),
                            branch: l.branch.clone(),
                            commits: site.as_ref().map_or_default(|s| l.work(s).0),
                            account,
                        },
                        (None, Some(l)) => Competitor {
                            number: n,
                            seat: l.seat.clone(),
                            state: l.state.clone(),
                            agent: Some(l.agent.clone()).filter(|r| !r.is_empty()),
                            branch: l.branch.clone(),
                            commits: l.commits.clone(),
                            account,
                        },
                        (None, None) => Competitor {
                            number: n,
                            seat: plan.seats[n - 1].clone(),
                            state: "waiting".to_owned(),
                            agent: None,
                            branch: String::new(),
                            commits: String::new(),
                            account,
                        },
                    }
                })
                .collect();
            let judges = live(true)
                .into_iter()
                .map(|l| Competitor {
                    number: l.number as usize,
                    seat: l.seat,
                    state: l.state.word().to_owned(),
                    agent: Some(l.agent),
                    branch: String::new(),
                    commits: String::new(),
                    account: None,
                })
                .collect();
            Some(ItemCompetition {
                item_id: item.id.clone(),
                plan,
                candidates,
                judges,
                verdicts: record.verdicts,
                judging: record.judging,
            })
        })
        .collect())
}

/// One item's review record, with the receipt it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemReview {
    pub item_id: String,
    pub receipt_id: String,
    pub review: nightshift_domain::review::Review,
}

/// The review record of every item of the shift that has a receipt; an item nobody commented on or
/// judged has an empty one.
///
/// # Errors
/// The layout keeps no receipts folder.
pub fn reviews(shift: &Shift) -> Result<Vec<ItemReview>, RecordError> {
    let folder = in_folder(&layout()?, &shift.dir, "receipts")?;
    Ok(shift
        .items
        .iter()
        .filter_map(|item| {
            let receipt_id = item.receipt_id.clone()?;
            let file = folder
                .join(&receipt_id)
                .join(nightshift_infra::reviews::FILE);
            Some(ItemReview {
                item_id: item.id.clone(),
                review: nightshift_infra::reviews::load(&file),
                receipt_id,
            })
        })
        .collect())
}
