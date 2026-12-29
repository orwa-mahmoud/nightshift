//! The steps of an item's review as the shift's event log keeps them, for the timeline to replay:
//! written where each happens, and once.

use std::path::Path;

use nightshift_domain::events::Kind;
use nightshift_domain::reading::Read;
use nightshift_domain::review_step::Step;
use nightshift_domain::shift_records::{agent_name_parts, AgentRole};
use serde_json::{Map, Value};

use crate::crew::competition;
use crate::crew::review_record;
use crate::project::site::Site;
use crate::receipt::receipts;
use crate::shift::events;

/// What the stream a review's steps are written to opens with.
pub const STREAM: &str = "review";

const ITEM: &str = "itemId";
const STEP: &str = "step";
const ROUND: &str = "round";
const REVISIONS: &str = "revisions";
const SERIOUS: &str = "serious";

/// One step as it was recorded.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub id: String,
    /// UNIX seconds.
    pub at: i64,
    pub item: String,
    /// Who did it; `None` for the Coordinator.
    pub role: Option<AgentRole>,
    pub step: Step,
    /// The `step`, the `round` from 1, the `revisions` by repository and whether a finding is
    /// `serious`, each where it applies.
    pub data: Map<String, Value>,
}

impl Told {
    fn round(&self) -> Option<u64> {
        self.data.get(ROUND)?.as_u64()
    }
}

/// The steps of every review whose events are in the folder `dir`, in the order they happened.
#[must_use]
pub fn steps_in(dir: &Path) -> Vec<Told> {
    events::read_streams(dir, STREAM)
        .events
        .into_iter()
        .filter(|e| e.kind == Kind::Review)
        .filter_map(|e| {
            let mut data = e.data;
            Some(Told {
                item: data.shift_remove(ITEM)?.as_str()?.to_owned(),
                step: Step::parse(data.get(STEP)?.as_str()?)?,
                role: agent_name_parts(&e.worker).map(|(_, role, _)| role),
                id: e.id,
                at: e.at,
                data,
            })
        })
        .collect()
}

/// The reviews of one item of a shift, as their steps are recorded.
pub struct Steps<'a> {
    /// The shift's own site.
    pub site: &'a Site,
    pub item: &'a str,
}

/// What a step says beside its kind.
#[derive(Default)]
pub struct Said<'a> {
    /// The agent that did it; empty for the Coordinator.
    pub by: &'a str,
    pub round: Option<u32>,
    /// What the work stood at: each repository, and its commit there.
    pub revisions: Vec<(String, String)>,
    pub serious: Option<bool>,
}

impl Steps<'_> {
    fn told(&self) -> Vec<Told> {
        self.site.path("events").map_or_default(|dir| {
            steps_in(&dir)
                .into_iter()
                .filter(|t| t.item == self.item)
                .collect()
        })
    }

    /// Hold the item's review steps while one is read and recorded; `None`, said, when the lock
    /// stays busy, and the step is recorded all the same.
    fn hold(&self) -> Option<crate::system::lock::PidLock> {
        const TRIES: u32 = 25;
        let dir = self
            .site
            .path("events")?
            .with_file_name(format!(".review-steps-{}.lock", self.item));
        let held = crate::system::lock::PidLock::acquire(&dir, TRIES);
        if held.is_none() {
            eprintln!(
                "nightshift: the review steps of item {} stayed locked at {}",
                self.item,
                dir.display()
            );
        }
        held
    }

    /// Record `step`.
    pub fn tell(&self, step: Step, said: Said<'_>) {
        let told = self.told();
        let round = said
            .round
            .map(u64::from)
            .or_else(|| told.iter().rev().find_map(Told::round));
        let mut data = Map::new();
        data.insert(ITEM.into(), self.item.into());
        data.insert(STEP.into(), step.key().into());
        if let Some(round) = round {
            data.insert(ROUND.into(), round.into());
        }
        if !said.revisions.is_empty() {
            let all: Map<String, Value> = said
                .revisions
                .into_iter()
                .map(|(place, commit)| (place, commit.into()))
                .collect();
            data.insert(REVISIONS.into(), all.into());
        }
        if let Some(serious) = said.serious {
            data.insert(SERIOUS.into(), serious.into());
        }
        // Several can fall in one second: the place in the item's own order keeps them apart.
        let own = crate::record::ids::random_hex(8);
        let id = format!("{STREAM}-{}-{:05}-{own}", self.item, told.len());
        let label = label(self.site, self.item);
        let note = events::Note {
            kind: Kind::Review,
            worker: said.by,
            item: &label,
            reason: "",
            data,
        };
        // The item's pages hold the same facts, so a step the log did not take stops nothing.
        if let Err(e) = events::append_as(self.site, &events::writer(STREAM), note, Some(id)) {
            eprintln!(
                "nightshift: a step of the review of item {} was not recorded: {e}",
                self.item
            );
        }
    }

    /// Record `step` unless it is the last thing that was recorded.
    pub fn tell_once(&self, step: Step, said: Said<'_>) {
        if self.told().last().is_none_or(|t| t.step != step) {
            self.tell(step, said);
        }
    }

    /// The Reviewer `reviewer` is asked to read `reads` in review `number`, of the round `round`.
    /// Work that was returned and changed since, with no fix on record, was fixed by whoever owns it.
    pub fn asked(&self, reviewer: &str, (number, round): (u32, u32), reads: &[Read]) {
        let told = self.told();
        let owner = reads.first().map_or("", |r| r.owner.as_str());
        let shift = self.site.selected_shift().unwrap_or_default();
        let is_ask = |t: &&Told| matches!(t.step, Step::Asked | Step::AskedAgain);
        // From where the last round was first asked for: every Reviewer of it says what it says.
        let last = told.iter().rev().find(is_ask).and_then(Told::round);
        let since = told.iter().position(|t| is_ask(&t) && t.round() == last);
        let role = agent_name_parts(reviewer).map(|(_, role, _)| role);
        let is_again = told
            .iter()
            .any(|t| is_ask(&t) && (t.role == role || t.round() != Some(u64::from(round))));
        let returned = since.is_some_and(|at| {
            let of = |step| told[at..].iter().any(|t| t.step == step);
            of(Step::ChangesRequested) && !of(Step::Fixed)
        });
        let revisions = self.revisions(reads);
        if returned && self.changed(number, reads) {
            self.tell(
                Step::Fixed,
                Said {
                    by: if owner == shift { "" } else { owner },
                    revisions: revisions.clone(),
                    ..Said::default()
                },
            );
        }
        self.tell(
            if is_again {
                Step::AskedAgain
            } else {
                Step::Asked
            },
            Said {
                by: reviewer,
                round: Some(round),
                revisions,
                serious: None,
            },
        );
    }

    /// Whether `reads` hold other files than the review before `number` read.
    fn changed(&self, number: u32, reads: &[Read]) -> bool {
        let shift = self.site.selected_shift().unwrap_or_default();
        (1..number)
            .rev()
            .map(|n| crate::crew::reading::of_review(self.site, &shift, self.item, n))
            .find(|before| !before.is_empty())
            .is_some_and(|before| !crate::crew::reading::same_work(&before, reads))
    }

    /// Whether the item's work went into the shift after the last review of it was asked for.
    #[must_use]
    pub fn is_integrated(&self) -> bool {
        let told = self.told();
        told.iter()
            .rev()
            .take_while(|t| !matches!(t.step, Step::Asked | Step::AskedAgain))
            .any(|t| t.step == Step::Integrated)
    }

    fn revisions(&self, reads: &[Read]) -> Vec<(String, String)> {
        reads
            .iter()
            .map(|r| (place(self.site, &r.repository), r.revision.commit.clone()))
            .collect()
    }

    /// A Builder sets to work on the item again after a review read it.
    pub fn taken_up(&self, builder: &str) {
        if !self.told().is_empty() {
            self.tell(
                Step::FixStarted,
                Said {
                    by: builder,
                    ..Said::default()
                },
            );
        }
    }
}

fn label(site: &Site, item: &str) -> String {
    nightshift_domain::punch::items(&crate::shift::punch_file::text(site))
        .into_iter()
        .find(|i| i.id == item)
        .map_or_default(|i| i.label)
}

/// What the timeline calls `repository`: its name, or its folder's in a project with one.
#[must_use]
pub fn place(site: &Site, repository: &str) -> String {
    if !repository.is_empty() {
        return repository.to_owned();
    }
    crate::checkout::work_target::owner_work_target(site)
        .unwrap_or_else(|_| site.workspace().to_path_buf())
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

/// The agent of `site` is over: a Reviewer that gave no verdict ended or was `cut` short, and a
/// Builder that set to work after a review and ended by itself made its fix. Said once each time.
pub fn over(site: &Site, cut: bool) {
    let Some((role, parent, item)) = competition::role_of(site) else {
        return;
    };
    let agent = site.selected_shift().unwrap_or_default();
    let shift = site.for_shift(&parent);
    let steps = Steps {
        site: &shift,
        item: &item,
    };
    // A stop and the agent's own end can both arrive: one at a time reads and records, so the
    // step is said once.
    let _held = steps.hold();
    let told = steps.told();
    let step = match role {
        AgentRole::Review(number) => {
            let asked = told.iter().rposition(|t| {
                t.role == Some(role) && matches!(t.step, Step::Asked | Step::AskedAgain)
            });
            let base = receipts::base(&shift, &label(&shift, &item), Some(&item));
            let said = review_record::page(&shift, &base, number).verdict.is_some();
            let told_already = asked.is_none_or(|at| {
                told[at..]
                    .iter()
                    .any(|t| matches!(t.step, Step::Ended | Step::Cancelled))
            });
            if said || told_already {
                return;
            }
            if cut {
                Step::Cancelled
            } else {
                Step::Ended
            }
        }
        AgentRole::Builder | AgentRole::Candidate(_) => {
            let last = told.last().map(|t| (t.step, t.role));
            if cut || last != Some((Step::FixStarted, Some(role))) {
                return;
            }
            Step::Fixed
        }
        AgentRole::Judge(_) => return,
    };
    steps.tell(
        step,
        Said {
            by: &agent,
            ..Said::default()
        },
    );
}
