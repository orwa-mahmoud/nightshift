//! What an agent's worker is told when it starts: its item, where it works or reads, who commits,
//! and for one that goes on, what is asked of it now and what its reviews found.

use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use crate::crew::review_record;
use crate::receipt::receipts;
use crate::shift::keep_folder;
use crate::system::clock::{local_now, Precision};
use nightshift_domain::commit_policy::Commits;
use nightshift_domain::shift_records::AgentRole;

use super::Agent;

impl Agent<'_> {
    /// The file that keeps what the item's Builder was asked after it first built it, for it and
    /// for whoever takes over.
    fn follow_ups(&self) -> Option<PathBuf> {
        self.site.path("follow-ups")
    }

    /// Keep the instruction this start gives with the Builder's records.
    pub(super) fn keep_follow_up(&self) -> std::io::Result<()> {
        let Some(file) = self.follow_ups().filter(|_| !self.o.follow_up.is_empty()) else {
            return Ok(());
        };
        crate::system::write::append(
            &file,
            &format!(
                "## {}\n\n{}\n\n",
                local_now(Precision::Second),
                self.o.follow_up
            ),
        )
    }

    pub(super) fn prompt(&self) -> String {
        match self.role {
            AgentRole::Candidate(number) => self.candidate_prompt(number),
            AgentRole::Judge(number) => self.judge_prompt(number),
            AgentRole::Review(_) => {
                let snags = self.parent.path("snag-log").unwrap_or_default();
                self.review_prompt(&snags.display().to_string())
            }
            AgentRole::Builder => self.builder_prompt(),
        }
    }

    /// What a Builder does with its changes. A candidate always commits: votes go to commits.
    fn leaves(&self) -> &'static str {
        match self.commits {
            _ if self.o.candidate > 0 => "commit on this branch",
            Commits::Builders => "commit on this branch",
            Commits::Coordinator => "leave your changes uncommitted in this worktree, since the Coordinator reviews them and commits them on this branch",
        }
    }

    /// Where a workspace's Builder finds its repositories; nothing in a project with one.
    fn repositories(&self) -> String {
        let own = crate::checkout::checkouts::recorded(&self.site).unwrap_or_default();
        let names: Vec<&str> = own
            .iter()
            .map(|c| c.repository.as_str())
            .filter(|n| !n.is_empty())
            .collect();
        if names.is_empty() {
            return String::new();
        }
        format!(
            " This folder holds a worktree for each repository of the item, each on the same branch name: {}. Run Git inside them.",
            names.join(", ")
        )
    }

    /// What one that goes on is asked now, and what its reviews found.
    fn to_do(&self) -> String {
        let mut out = String::new();
        let pages = review_record::pages(&self.parent, &self.receipt);
        if !pages.is_empty() {
            let pages: Vec<String> = pages.iter().map(|p| p.display().to_string()).collect();
            out.push_str(" Read what its reviews found: ");
            out.push_str(&pages.join(", "));
            out.push('.');
        }
        if let Some(file) = self.follow_ups().filter(|f| f.holds_file()) {
            out.push_str(" Read everything asked since it was first built, oldest first, in ");
            out.push_str(&file.display().to_string());
            out.push('.');
        }
        if !self.o.follow_up.is_empty() {
            out.push_str(" Now do this: ");
            out.push_str(&self.o.follow_up);
        }
        out
    }

    /// What a worker knows of the end of its worktree, after everything else it is told.
    fn ends(&self) -> String {
        let said = keep_folder::said(&self.site);
        if said.is_empty() {
            return said;
        }
        format!(" {said}")
    }

    fn builder_prompt(&self) -> String {
        let (you, item) = (self.you(), &self.o.item);
        // The shift's own records are outside the agent's worktree, so it is told where they are.
        let receipt = format!(
            "write the item's receipt in the file {}",
            receipts::path(&self.parent, &self.label, Some(item)).display()
        );
        let (leaves, places) = (self.leaves(), self.repositories() + &self.ends());
        if self.resume {
            format!("{you}. You are resuming the item: continue from the work already in this worktree, commits and uncommitted files included, and do not start over.{places} As the Agents section of the nightshift skill says: read the item with ns punch-list item {item}, {leaves}, {receipt}, never tick it, then stop.{}", self.to_do())
        } else {
            format!("{you}. Work only that item of its punch list, in this worktree, as the Agents section of the nightshift skill says: read it with ns punch-list item {item}, {leaves}, {receipt}, never tick it, then stop.{places}")
        }
    }

    fn candidate_prompt(&self, number: u32) -> String {
        let (you, item) = (self.you(), &self.o.item);
        let begin = if self.resume {
            format!("You are resuming candidate {number} of the item's competition: continue from the work already in this worktree, commits and uncommitted files included, and do not start over")
        } else {
            format!("You build candidate {number} of the item's competition, apart from the other candidates")
        };
        let more = if self.resume {
            self.to_do()
        } else {
            String::new()
        };
        format!("{you}. {begin}. As the Agents section of the nightshift skill says under Competitions: read the item with ns punch-list item {item}, work it fully in this worktree and {}.{} Do not write the item's receipt and never tick it: write your own account, what you built, the checks you ran with their results and what you did not verify, to the file ns competition account --item {item} --candidate {number} prints. Then stop.{more}", self.leaves(), self.repositories() + &self.ends())
    }

    fn judge_prompt(&self, number: u32) -> String {
        let (you, item) = (self.you(), &self.o.item);
        format!("{you}. You compare the candidates of the item's competition, as the Agents section of the nightshift skill says under Competitions. Read the item with ns punch-list item {item} and list the candidates with ns competition show --item {item}: each has a branch and its own account. Read the candidates' work where it is: {}. Compare them against the item's criteria, checks and evidence. Those checkouts belong to others: change no file in them, and do not commit, switch branch, stash or clean there. {} Then stop.", self.judge_places(), crate::crew::judging::orders(&self.parent, &self.shift(), item, number))
    }
}
