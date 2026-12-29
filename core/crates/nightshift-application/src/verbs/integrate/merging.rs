//! Merging a Builder's branches into the shift, and what stands in the way of it.

use crate::system::fs::OnDisk as _;
use crate::system::process::Run as _;
use std::fmt::Write as _;
use std::path::Path;

use crate::checkout::git;
use crate::checkout::work_target;
use crate::crew::integration;
use crate::crew::integration::{Part, Reviewed, Since};
use crate::crew::own_work;
use crate::crew::review_steps::Said;
use crate::record::records;
use crate::system::process;
use nightshift_domain::made_again::is_secret;
use nightshift_domain::review_step::Step;
use nightshift_domain::worktree_keep::named;
use nightshift_domain::{agent_line, put};

use super::{ok, Work};
use crate::verbs;

/// What Git `said` stops a merge: its sentence about the files in the way with each of them, which it
/// lists behind a tab, or its last line when it names none.
fn in_the_way(said: &str) -> String {
    let lines: Vec<&str> = said.trim_end().lines().collect();
    let files: Vec<&str> = lines
        .iter()
        .filter_map(|line| line.strip_prefix('\t'))
        .collect();
    let sentence = lines
        .iter()
        .position(|line| line.starts_with('\t'))
        .and_then(|first| lines.get(first.checked_sub(1)?));
    sentence.map_or_else(
        || (*lines.last().unwrap_or(&"git failed")).to_owned(),
        |sentence| format!("{sentence} {}", files.join(", ")),
    )
}

impl Work<'_> {
    /// Say what else is in the worktree of `p`, this command's own line left out: it may have been
    /// typed there. A merge reads the branch and leaves that folder alone, so nothing waits for it.
    fn say_occupied(p: &Part) {
        if p.unreachable.is_some() || !p.path.holds_folder() {
            return;
        }
        // One that cannot be told keeps the folder later, with the reason.
        let own = process::line();
        let inside: Vec<String> = process::inside(&p.path)
            .unwrap_or_default()
            .iter()
            .filter(|one| !own.contains(&one.pid))
            .map(ToString::to_string)
            .collect();
        if !inside.is_empty() {
            ok(&format!(
                "{} its folder stays while {} is in {}; the merge does not wait for that",
                p.name(),
                named(&inside),
                p.path.display()
            ));
        }
    }

    /// Say which files of `p` Git ignores and a merge leaves behind, and how one that belongs to the
    /// work comes along. A file that holds a secret is never the one to add.
    fn say_private(p: &Part) {
        if p.private.is_empty() {
            return;
        }
        let (secret, plain): (Vec<String>, Vec<String>) =
            p.private.iter().cloned().partition(|f| is_secret(f));
        let mut said = format!(
            "{} keeps files Git ignores in {}, which no merge brings along: {}",
            p.name(),
            p.path.display(),
            named(&[plain.clone(), secret].concat())
        );
        if let Some(first) = plain.first() {
            put!(
                said,
                "; add each one that belongs to the work, as with `git -C \"{}\" add -f \"{first}\"`, commit it and run this again",
                p.path.display()
            );
        }
        println!("warn {said}");
    }

    /// The agents at work in `paths`, each as what keeps the work from being merged.
    fn at_work(&self, agent: &str, paths: &[&Path]) -> Vec<(String, String)> {
        integration::using(&self.site, &self.shift, agent, paths)
            .into_iter()
            .map(|who| {
                (
                    format!("work {} is still at work on it", agent_line::words(&who)),
                    verbs::once_it_ended(&self.shift, "run this again"),
                )
            })
            .collect()
    }

    /// What keeps the branch of `p` from holding the work its Builder left.
    fn unsettled(p: &Part) -> Vec<(String, String)> {
        let name = p.name();
        if let Some(why) = &p.unreachable {
            return vec![(
                format!("{name} the worktree of its Builder cannot be reached, so what it holds is not known: {why}"),
                format!(
                    "bring the disk or the folder back, then run this again; only when it was deleted for good, `git -C \"{}\" worktree remove \"{}\"` drops Git's record of it",
                    p.history.display(),
                    p.path.display()
                ),
            )];
        }
        if let Some(command) = p.unfinished {
            return vec![(
                format!("{name} git {command} is not finished in {}", p.path.display()),
                format!(
                    "finish it there, or give it up, as `git -C \"{}\" status` says, then run this again",
                    p.path.display()
                ),
            )];
        }
        let own = work_target::Worktree::read(&p.record).ok().flatten();
        let mut out: Vec<(String, String)> = p
            .stray()
            .map(|side| {
                let back = own
                    .as_ref()
                    .map_or_default(|w| own_work::bring_back(w, side));
                (
                    format!(
                        "{name} commit {} is {}, not on {}",
                        side.short(),
                        side.place(),
                        p.branch
                    ),
                    format!("put it there with `{back}`, then run this again"),
                )
            })
            .collect();
        if p.dirty {
            out.push((
                format!("{name} holds edits that are not committed in {}", p.path.display()),
                format!("commit the reviewed edits there, new files included, on {}, then run this again", p.branch),
            ));
        } else if p.elsewhere && out.is_empty() {
            out.push((
                format!("{name} is not on {} in {}", p.branch, p.path.display()),
                format!(
                    "go back to it with `git -C \"{}\" checkout {}`, then run this again",
                    p.path.display(),
                    p.branch
                ),
            ));
        }
        out
    }

    /// What keeps the work of `parts` from counting as the item's, each with what to do about it:
    /// what is not settled in those that wait to be merged, and what any of them lacks of its
    /// review, however it came into the shift.
    fn unready(&self, agent: &str, parts: &[&Part]) -> Vec<(String, String)> {
        let work: Vec<&&Part> = parts
            .iter()
            .filter(|p| p.waits() || p.holds_work())
            .collect();
        if work.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<(String, String)> = work
            .iter()
            .filter(|p| p.waits())
            .flat_map(|p| Self::unsettled(p))
            .collect();
        let asked = integration::needs_review(&self.site, &self.o.item);
        let mut lacking = self.findings(agent);
        let mut unread = Vec::new();
        for p in work.iter().filter(|p| !Self::waived(p)) {
            let reviewed = integration::reviewed(&self.site, (&self.shift, agent, &self.o.item), p);
            if asked || p.waits() && reviewed != Reviewed::No {
                let now = p.now.short();
                unread.extend(self.unreviewed(p.name(), reviewed, &now, &Since::default()));
            }
        }
        if self.wants_review() {
            out.append(&mut unread);
        }
        // A finding is settled or set aside by name; saying why no review was made settles none.
        if self.findings_hold() {
            out.append(&mut lacking);
        }
        for (why, _) in unread.iter().chain(&lacking) {
            println!("warn {why}");
        }
        out
    }

    /// Merge one repository's work; what stands in the way stays in the shift's worktree.
    fn merge(&self, p: &Part) -> Result<(), (String, String)> {
        let (name, into) = (p.name(), p.into.display());
        let conflicts = || {
            git::read(&p.into, &["diff", "--name-only", "--diff-filter=U"], 16_384)
                .map_or_default(|(text, _)| text.lines().collect::<Vec<_>>().join(", "))
        };
        let settle = format!("settle it in {into} and commit, then run this again");
        if let Ok(Some(command)) = git::unfinished(&p.into) {
            return Err((
                format!(
                    "{name} a {command} is still open in {into}: {}",
                    conflicts()
                ),
                settle,
            ));
        }
        let note = |field: &str, value: &str| {
            records::set(&p.record, field, value).map_err(|e| {
                (
                    format!("{name} its record was not written: {e}"),
                    verbs::write_again(&self.site),
                )
            })
        };
        if records::field(&p.record, integration::BEFORE).is_none() {
            note(integration::BEFORE, &git::head(&p.into).unwrap_or_default())?;
        }
        if !self.o.unreviewed.is_empty() {
            note(integration::UNREVIEWED, &p.now.commit)?;
        }
        let out =
            crate::checkout::git::command(&p.into, &["merge", "--no-ff", "--no-edit", &p.branch])
                .output();
        let said = match out {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => crate::system::process::all_it_said(&o),
            Err(e) => e.to_string(),
        };
        let files = conflicts();
        if files.is_empty() {
            return Err((
                format!(
                    "{name} git could not merge {} in {into}: {}",
                    p.branch,
                    in_the_way(&said)
                ),
                "settle what Git named, then run this again".to_owned(),
            ));
        }
        Err((
            format!("{name} conflicts with the shift in {files}"),
            settle,
        ))
    }

    /// Say what of the part is merged already, and what of its Builder's work stays out.
    fn say_standing(p: &Part) {
        if !p.waits() && p.holds_work() {
            ok(&format!(
                "{} already merged into {}",
                p.name(),
                p.into_branch
            ));
        } else if !p.waits() {
            ok(&format!("{} nothing to merge", p.name()));
        }
        if let (Some(why), false) = (&p.unreachable, p.waits()) {
            println!(
                "warn {} the worktree of its Builder cannot be reached: {why}",
                p.name()
            );
        }
        Self::say_private(p);
        for side in p.sides.iter().filter(|s| s.taken_back) {
            println!(
                "warn {} its Builder took commit {} back; only {} still names it",
                p.name(),
                side.short(),
                p.path.display()
            );
        }
    }

    /// Merge what waits. Answers whether everything asked for is in, and `None` when nothing was
    /// touched because something stands in the way.
    pub(super) fn merge_all(&self, agent: &str, parts: &[Part]) -> Option<bool> {
        let chosen: Vec<&Part> = parts.iter().filter(|p| self.chosen(p)).collect();
        let mut waiting = Vec::new();
        let mut paths: Vec<&Path> = Vec::new();
        for p in &chosen {
            // Its resources go with the merge, so nobody may still need them either.
            paths.push(&p.path);
            if p.waits() {
                waiting.push(*p);
                paths.push(&p.into);
            }
        }
        if !Self::refused(&self.at_work(agent, &paths)) {
            return None;
        }
        for p in &waiting {
            Self::say_occupied(p);
        }
        for p in &chosen {
            Self::say_standing(p);
        }
        if !Self::refused(&self.unready(agent, &chosen)) {
            return None;
        }
        let merged = |p: &&&Part| !p.waits() && p.holds_work() && !Self::waived(p);
        let mut named = !waiting.is_empty();
        for p in chosen.iter().filter(merged) {
            self.waive_part(p).ok()?;
            named = true;
        }
        if named {
            self.waive(&format!("the work of {}", agent_line::words(agent)));
        }
        let mut good = true;
        for p in &waiting {
            match self.merge(p) {
                Ok(()) => ok(&format!(
                    "{} merged {} into {}, {} commit(s)",
                    p.name(),
                    p.branch,
                    p.into_branch,
                    p.built.len()
                )),
                Err((why, repair)) => {
                    good = false;
                    verbs::refuse(&why, Some(&repair));
                }
            }
        }
        if !good {
            self.steps().tell_once(Step::MergeFailed, Said::default());
        }
        Some(good)
    }
}

#[cfg(test)]
mod tests {
    use super::in_the_way;

    #[test]
    fn a_merge_that_edits_stand_in_the_way_of_names_the_files() {
        let said = "Updating 1a2b3c4..5d6e7f8\nerror: Your local changes to the following files would be overwritten by merge:\n\tsrc/a.rs\n\tsrc/b.rs\nPlease commit your changes or stash them before you merge.\nAborting\nMerge with strategy ort failed.\n";
        assert_eq!(
            in_the_way(said),
            "error: Your local changes to the following files would be overwritten by merge: src/a.rs, src/b.rs"
        );
        assert_eq!(
            in_the_way("fatal: refusing to merge\n"),
            "fatal: refusing to merge"
        );
    }
}
