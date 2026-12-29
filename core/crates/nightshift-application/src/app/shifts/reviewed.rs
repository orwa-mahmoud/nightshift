//! What was judged of a shift's items: competitions between candidates, and the owner's reviews.

use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::crew::competition::AgentNow;
use crate::crew::review_record;
use crate::project::site::Site;
use nightshift_domain::competition::Candidate;
use nightshift_domain::reviewers::{Reviewers, Round};

use super::{Shift, ShiftItem};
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

impl Competitor {
    /// As its agent stands now, without its commits.
    fn live(agent: &AgentNow) -> Self {
        Self {
            number: agent.number as usize,
            seat: agent.seat.clone(),
            state: agent.state.word().to_owned(),
            agent: Some(agent.agent.clone()),
            branch: agent.branch.clone(),
            commits: String::new(),
            account: None,
        }
    }

    /// As the record kept it, once its agent is gone.
    fn kept(candidate: &Candidate) -> Self {
        Self {
            number: candidate.number,
            seat: candidate.seat.clone(),
            state: candidate.state.clone(),
            agent: Some(candidate.agent.clone()).filter(|name| !name.is_empty()),
            branch: candidate.branch.clone(),
            commits: candidate.commits.clone(),
            account: None,
        }
    }

    /// Before its agent started: only the seat the item names is known.
    fn waiting(number: usize, seat: String) -> Self {
        Self {
            number,
            seat,
            state: "waiting".to_owned(),
            agent: None,
            branch: String::new(),
            commits: String::new(),
            account: None,
        }
    }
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

/// The site of a shift that is live; `None` for a filed one.
fn live_site(project: &Path, shift: &Shift) -> Option<Site> {
    if shift.archive.is_some() {
        return None;
    }
    Site::open(project, Some(shift.live_name.clone())).ok()
}

/// The name an item's receipt has, or will have once it is written, which its folder has already.
fn receipt_base(site: Option<&Site>, item: &ShiftItem) -> Option<String> {
    item.receipt_id.clone().or_else(|| {
        let label = format!("{}. {}", item.number, item.title);
        site.map(|s| crate::receipt::receipts::base(s, &label, Some(&item.id)))
    })
}

/// The competition of every item of the shift that has one. A candidate whose agent is gone shows
/// as the record kept it.
///
/// # Errors
/// The layout keeps no receipts folder.
pub fn competitions(project: &Path, shift: &Shift) -> Result<Vec<ItemCompetition>, RecordError> {
    use crate::crew::competition as on_disk;
    let folder = in_folder(&layout()?, &shift.dir, "receipts")?;
    // A filed shift has no live agents to read; its record says how each candidate ended.
    let site = live_site(project, shift);
    Ok(shift
        .items
        .iter()
        .filter_map(|item| {
            let plan = item.competition.clone()?;
            let base = receipt_base(site.as_ref(), item);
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
                    let account = base
                        .as_ref()
                        .map(|b| {
                            folder
                                .join(b)
                                .join(on_disk::account_name(u32::try_from(n).unwrap_or(0)))
                        })
                        .filter(|f| f.holds_file())
                        .map(|f| relative(project, &f));
                    let known = now
                        .iter()
                        .find(|l| l.number as usize == n)
                        .map(|l| Competitor {
                            commits: site.as_ref().map_or_default(|s| l.work(s).0),
                            ..Competitor::live(l)
                        })
                        .or_else(|| {
                            let kept = record.candidates.iter().find(|l| l.number == n)?;
                            Some(Competitor::kept(kept))
                        })
                        .unwrap_or_else(|| Competitor::waiting(n, plan.seats[n - 1].clone()));
                    Competitor { account, ..known }
                })
                .collect();
            let judges = live(true)
                .iter()
                .map(|l| Competitor {
                    // A Judge changes nothing, so its branch says nothing.
                    branch: String::new(),
                    ..Competitor::live(l)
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
            let file = folder.join(&receipt_id).join(crate::crew::reviews::FILE);
            Some(ItemReview {
                item_id: item.id.clone(),
                review: crate::crew::reviews::load(&file),
                receipt_id,
            })
        })
        .collect())
}

/// One review another agent made of an item's work, as its page says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentReview {
    pub item_id: String,
    pub number: u32,
    /// The page, relative to the project.
    pub path: String,
    pub page: nightshift_domain::review_page::Page,
}

/// Every review other agents made of the shift's items, by item and then oldest first; one that
/// goes on has no verdict yet.
///
/// # Errors
/// The layout keeps no receipts folder.
pub fn agent_reviews(project: &Path, shift: &Shift) -> Result<Vec<AgentReview>, RecordError> {
    let folder = in_folder(&layout()?, &shift.dir, "receipts")?;
    let site = live_site(project, shift);
    let mut out = Vec::new();
    for item in &shift.items {
        let Some(base) = receipt_base(site.as_ref(), item) else {
            continue;
        };
        for page in review_record::pages_in(&folder.join(base)) {
            out.push(AgentReview {
                item_id: item.id.clone(),
                number: review_record::number(&page).unwrap_or_default(),
                path: relative(project, &page),
                page: review_record::read(&page),
            });
        }
    }
    Ok(out)
}

/// The rounds of an item that several Reviewers read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewRounds {
    pub item_id: String,
    pub who: Reviewers,
    pub rounds: Vec<Round>,
}

/// The rounds of every item of the shift that was reviewed, from the `reviews` and the shift's list
/// `punch`, which says who reviews, how they agree and for how many rounds.
#[must_use]
pub fn review_rounds(reviews: &[AgentReview], shift: &Shift, punch: &str) -> Vec<ReviewRounds> {
    shift
        .items
        .iter()
        .filter_map(|item| {
            let of: Vec<_> = reviews
                .iter()
                .filter(|r| r.item_id == item.id)
                .map(|r| (r.page.turn_of(r.number), r.page.verdict))
                .collect();
            let who = nightshift_domain::plan_records::reviewers_of(punch, &item.id);
            (!of.is_empty()).then(|| ReviewRounds {
                item_id: item.id.clone(),
                rounds: who.rounds(&of),
                who,
            })
        })
        .collect()
}
