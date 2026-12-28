//! Work the Coordinator built in the shift itself, which passes the same review as a Builder's.

use std::path::Path;

use crate::checkout::checkouts;
use crate::checkout::checkouts::Checkout;
use crate::checkout::git;
use crate::checkout::repositories;
use crate::crew::integration;
use crate::crew::integration::Reviewed;
use crate::crew::reading;
use crate::shift::shift_log;
use nightshift_domain::agent_line;
use nightshift_domain::shift_records::{agent_name, AgentRole};

use super::{ok, unread, Work};
use crate::verbs;

impl Work<'_> {
    /// What is still to be read of what the Coordinator built in the checkout `c`, with how to
    /// settle it.
    fn own_reading(&self, c: &Checkout) -> Result<Option<(String, String)>, u8> {
        let (mut reviewed, since) =
            integration::own_reviewed(&self.site, (&self.shift, &self.o.item), c)
                .map_err(|why| unread(&why))?;
        let name = if c.repository.is_empty() {
            "the work"
        } else {
            &c.repository
        };
        let now = git::head(&c.worktree.path).unwrap_or_default();
        let now: String = now.chars().take(7).collect();
        if !self.o.commits_of.is_empty() && !since.changed.is_empty() && since.edits.is_empty() {
            if let Reviewed::Changed(reader, _) = reviewed {
                shift_log::note(
                    &self.site,
                    &format!(
                        "item {} stands as {} read it; what changed its files since belongs to item {}: {}",
                        self.o.item,
                        agent_line::words(&reader),
                        self.o.commits_of,
                        since.changed.join("; ")
                    ),
                );
                reviewed = Reviewed::As(reader);
            }
        }
        if matches!(reviewed, Reviewed::As(_)) && !since.beside.is_empty() {
            println!(
                "warn {name} has commits since its review, in files it did not read: {}; have them reviewed too if they belong to item {}",
                since.beside.join("; "),
                self.o.item
            );
        }
        Ok(self.unreviewed(name, reviewed, &now, &since))
    }

    /// Whether what the Coordinator built itself may count as integrated: in the shift already, it
    /// passes the same review as a Builder's work does.
    pub(super) fn own_work(&self) -> Result<(), u8> {
        let scope = repositories::scope_of(&self.site, &self.o.item).map_err(|why| unread(&why))?;
        let places: Vec<Checkout> = checkouts::worked(&self.site)
            .map_err(|why| unread(&why))?
            .into_iter()
            .filter(|c| c.repository.is_empty() || scope.iter().any(|r| r.name == c.repository))
            .filter(|c| {
                self.o.repositories.is_empty() || self.o.repositories.contains(&c.repository)
            })
            .collect();
        let asked = integration::needs_review(&self.site, &self.o.item);
        let mut wrong = Vec::new();
        if asked {
            wrong.extend(self.reading_now(&places));
        }
        if self.wants_review() && wrong.is_empty() {
            for c in &places {
                wrong.extend(self.own_reading(c)?);
            }
        }
        let open = self.findings(&self.shift);
        if asked {
            wrong.extend(open);
        } else {
            for (why, _) in open {
                println!("warn {why}");
            }
        }
        if !Self::refused(&wrong) {
            return Err(1);
        }
        self.waive("the Coordinator's own work");
        ok(&format!(
            "item {} has no Builder's work to merge; what the Coordinator built is in the shift already",
            self.o.item
        ));
        if asked {
            self.integrated(
                places
                    .iter()
                    .map(|c| (c.repository.as_str(), c.worktree.path.as_path())),
            );
        }
        Ok(())
    }

    /// The Reviewers of this item that read `places` now.
    fn reading_now(&self, places: &[Checkout]) -> Vec<(String, String)> {
        let paths: Vec<&Path> = places.iter().map(|c| c.worktree.path.as_path()).collect();
        let mine: Vec<String> = reading::reviews(&self.site, &self.shift, &self.o.item)
            .into_iter()
            .map(|n| agent_name(&self.shift, AgentRole::Review(n), &self.o.item))
            .collect();
        reading::readers(&self.site, &self.shift, &paths)
            .into_iter()
            .filter(|who| mine.contains(who))
            .map(|who| {
                (
                    format!("work {} is still reading it", agent_line::words(&who)),
                    verbs::once_it_ended(&self.shift, "run this again"),
                )
            })
            .collect()
    }
}
