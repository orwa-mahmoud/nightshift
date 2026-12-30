//! What the work still lacks of its review: findings nobody settled, and changes nobody read.

use crate::crew::competition;
use crate::crew::integration;
use crate::crew::integration::{Part, Reviewed, Since};
use crate::crew::review_rounds;
use crate::record::records;
use crate::shift::shift_log;
use nightshift_domain::agent_line;

use super::Work;
use crate::verbs;

impl Work<'_> {
    /// Whether the plan asks for a review that nobody said could not be made.
    pub(super) fn wants_review(&self) -> bool {
        integration::needs_review(&self.site, &self.o.item) && self.o.unreviewed.is_empty()
    }

    /// The item's hard limit of rounds, when it is spent.
    fn spent(&self) -> Option<u32> {
        let base = integration::receipt_base(&self.site, &self.o.item);
        review_rounds::spent(&self.site, (&self.shift, &self.o.item), &base)
    }

    /// Whether a finding that stands holds the work. Where Reviewers vote, their vote does, until
    /// the last round they have went against it.
    pub(super) fn findings_hold(&self) -> bool {
        let who = review_rounds::reviewers(&self.site, &self.o.item);
        let base = integration::receipt_base(&self.site, &self.o.item);
        let of = (&*self.shift, &*self.o.item);
        let is_lost =
            || self.spent().is_some() && review_rounds::against(&self.site, of, &base).is_some();
        !who.numbers.is_empty() && (!who.vote_settles() || is_lost())
    }

    /// How a new review of the item is asked for.
    fn review_again(&self) -> String {
        let start = format!(
            "`ns start-agent --item {} --review --shift {}`",
            self.o.item, self.shift
        );
        if self.ticked {
            format!(
                "open the box of item {} again, then start one with {start}",
                self.o.item
            )
        } else {
            format!("start one with {start}")
        }
    }

    /// The findings on the work of `owner` that nobody settled, each with how it is settled.
    pub(super) fn findings(&self, owner: &str) -> Vec<(String, String)> {
        let item = &self.o.item;
        let fixed = if self.spent().is_some() {
            "no further review starts, so settle it yourself: fix it, or leave it as it is, and say which".to_owned()
        } else {
            format!(
                "have it fixed and the fix reviewed: {}; or set it aside",
                self.review_again()
            )
        };
        integration::open_findings(&self.site, (&self.shift, owner, item))
            .into_iter()
            .map(|open| {
                let (review, f) = (open.review, open.finding);
                (
                    format!(
                        "finding {} of review {review} is open, {}: {}",
                        f.number,
                        f.weight(),
                        f.what
                    ),
                    format!(
                        "{fixed} with `ns review set-aside --item {item} --review {review} --finding {} --why \"<reason>\" --shift {}`",
                        f.number,
                        self.shift
                    ),
                )
            })
            .chain(self.unread(owner))
            .collect()
    }

    /// The lines under the findings of the reviews of `owner`'s work that nobody can read as one.
    fn unread(&self, owner: &str) -> Vec<(String, String)> {
        integration::unread_findings(&self.site, (&self.shift, owner, &self.o.item))
            .into_iter()
            .map(|(review, page, line)| {
                (
                    format!("finding review {review} holds a line that cannot be read as one: {line:?}"),
                    format!(
                        "in {}, write it as - [ ] <number>. serious · <what is wrong>, with minor for a small one, or move it above the findings when it is none; then run this again",
                        page.display()
                    ),
                )
            })
            .collect()
    }

    /// What `reviewed` lacks of the review the plan asks for on `name`, now at `now`; `since` are
    /// the commits made after it, where they are known.
    pub(super) fn unreviewed(
        &self,
        name: &str,
        reviewed: Reviewed,
        now: &str,
        since: &Since,
    ) -> Option<(String, String)> {
        let (item, shift) = (&self.o.item, &self.shift);
        let again = format!(
            "{}, or, when it cannot be made, say why with `ns integrate --item {item} --without-review \"<reason>\" --shift {shift}`",
            self.review_again()
        );
        match reviewed {
            Reviewed::As(_) | Reviewed::AsAll { .. } => None,
            Reviewed::Spent(rounds) => {
                self.spent_after.set(Some(rounds));
                None
            }
            Reviewed::No => Some((format!("{name} was not reviewed yet"), again)),
            Reviewed::Waits { missing, of } => {
                let missing: Vec<String> = missing.iter().map(ToString::to_string).collect();
                Some((
                    format!(
                        "{name} still waits for {} of its {of} Reviewers, by number {}",
                        missing.len(),
                        missing.join(", ")
                    ),
                    format!("{again}; the same command starts each of them in turn"),
                ))
            }
            Reviewed::Against(votes) => Some((
                format!("{name} was voted against: only {votes}"),
                format!(
                    "have what they found fixed and the fix reviewed: {}",
                    self.review_again()
                ),
            )),
            Reviewed::Unclear(why) => Some((
                format!("{name} has several Reviewers, and the plan does not say how they agree: {why}"),
                "write it that way in the plan's `Reviewing:` line, then run this again".to_owned(),
            )),
            Reviewed::NoVerdict(reader) => Some((
                format!("{name} was read by {}, whose review ended without a verdict", agent_line::words(&reader)),
                format!("{again}; when its page holds what it found in words, record that with `ns review finding --item {item} --what \"<problem>\" --shift {shift}` and `ns review finish --item {item} --shift {shift}`"),
            )),
            Reviewed::Changed(reader, at) => {
                let mut what = since.changed.clone();
                if !since.edits.is_empty() {
                    what.push(format!(
                        "edits that are not committed: {}",
                        since.edits.join(", ")
                    ));
                }
                let made = if what.is_empty() {
                    String::new()
                } else {
                    format!(", since then {}", what.join("; "))
                };
                let theirs = |id: &str| {
                    format!("go on with `ns integrate --item {item} --commits-of {id} --shift {shift}`")
                };
                let repair = match &since.item {
                    _ if since.changed.is_empty() => again,
                    Some(other) => format!(
                        "what changed was built for item {other}: {}; or {again}",
                        theirs(other)
                    ),
                    None => format!(
                        "{again}; when those commits are another item's, {}, with that item's id in place of ID",
                        theirs("ID")
                    ),
                };
                Some((
                    format!(
                        "{name} changed since {} read it: {} then, {now} now{made}",
                        agent_line::words(&reader),
                        at.short()
                    ),
                    repair,
                ))
            }
        }
    }

    /// Whether the commit `p` stands on was said to go on without its review.
    pub(super) fn waived(p: &Part) -> bool {
        records::field(&p.record, integration::UNREVIEWED).as_ref() == Some(&p.now.commit)
    }

    /// The candidates the verdict did not take whose work is in the shift all the same, and that no
    /// review of the shift has read there.
    fn not_taken(&self, agent: &str) -> Result<Vec<(String, Part)>, u8> {
        let mut out = Vec::new();
        for other in competition::agents(&self.site, &self.shift, &self.o.item, false) {
            if other.agent == agent {
                continue;
            }
            let all = integration::parts(&self.site, &other.agent).map_err(|why| {
                verbs::refuse(
                    &format!("work of {} {why}", agent_line::words(&other.agent)),
                    Some("settle what it names, then run this again"),
                )
            })?;
            let of = (&*self.shift, &*other.agent, &*self.o.item);
            out.extend(
                all.into_iter()
                    .filter(|p| p.merged && !p.built.is_empty() && !Self::waived(p))
                    .filter(|p| !integration::reviewed(&self.site, of, p).is_read())
                    .map(|p| (other.agent.clone(), p)),
            );
        }
        Ok(out)
    }

    /// Whether only what the item's verdict took counts as integrated: work of another candidate
    /// that came into the shift has to be reviewed there too.
    pub(super) fn only_the_taken(&self, agent: &str) -> Result<(), u8> {
        let mut wrong = Vec::new();
        for (other, p) in self.not_taken(agent)? {
            let why = format!(
                "{} {} was not taken, and its work is in {}",
                p.name(),
                agent_line::words(&other),
                p.into_branch
            );
            if self.wants_review() {
                wrong.push((why, format!(
                    "take out what is not meant to stay, commit, and have the shift as it is then reviewed: {}",
                    self.review_again()
                )));
            } else {
                println!("warn {why}");
                self.waive_part(&p)?;
            }
        }
        if Self::refused(&wrong) {
            Ok(())
        } else {
            Err(1)
        }
    }

    /// Keep with the worktree of `p` that its commit goes on without a review, when that was said.
    pub(super) fn waive_part(&self, p: &Part) -> Result<(), u8> {
        if self.o.unreviewed.is_empty() {
            return Ok(());
        }
        records::set(&p.record, integration::UNREVIEWED, &p.now.commit).map_err(|e| {
            verbs::refuse(
                &format!("{} its record was not written: {e}", p.name()),
                Some(&verbs::write_again(&self.site)),
            )
        })
    }

    /// Say in the shift log why the work of `who` goes on without its review, or past its last one.
    pub(super) fn waive(&self, who: &str) {
        if let Some(rounds) = self.spent_after.get() {
            let said = format!(
                "merging {who}, item {}, past its {rounds} rounds of review, the most its plan allows: the Coordinator settled what was left",
                self.o.item
            );
            println!("warn {said}");
            shift_log::note(&self.site, &said);
        }
        if self.o.unreviewed.is_empty() {
            return;
        }
        shift_log::note(
            &self.site,
            &format!("merging {who} without its review: {}", self.o.unreviewed),
        );
    }
}
