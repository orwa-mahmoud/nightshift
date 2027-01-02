//! The morning page's review sections: the items, what to review first and why, the interruptions,
//! the parked decisions and the snags.

use nightshift_domain::morning_read::{
    collapse_repeats, log_lines, not_fixed, order_review, parked, review, LogLines, Owner, Parked,
    Signaled,
};
use nightshift_domain::punch::{item_id_for, item_is_closed, ItemState};
use nightshift_domain::shift_records::standings;

use super::{left_behind, plural, read, some, Page, Section, Signals, DASH, REVIEW_ARTIFACT};
use crate::crew::agents;
use crate::crew::integration;
use crate::receipt::evidence;
use crate::shift::shift_page::REVIEW_DISPOSITIONS;

impl Page<'_> {
    pub(super) fn items_section(&self) -> Section {
        self.punch.as_ref()?;
        let mut sec = Vec::new();
        for (item, state) in standings(self.punch_text(), "ticked") {
            sec.push(format!(
                "- {} {DASH} {state}{}",
                self.link(&item.label, &item.id),
                self.trouble(&item.label)
            ));
            match evidence::problems(self.site, self.punch_text(), &item.label) {
                Ok(p) if !p.is_empty() => sec.push(format!("  - evidence: {}", p.join(", "))),
                Ok(_) => {}
                Err(e) => sec.push(format!(
                    "  - evidence: could not be checked - {}",
                    e.lines().next().unwrap_or("")
                )),
            }
        }
        some(sec)
    }

    pub(super) fn review_signals(s: &Signals) -> String {
        let mut parts = Vec::new();
        if s.evidence > 0 {
            parts.push(plural(s.evidence, "evidence problem"));
        }
        parts.extend(left_behind(s));
        parts.join(", ")
    }

    /// Each change group with its item's signals, then each item with no commits that has
    /// evidence problems, parked decisions or snags.
    pub(super) fn review_rows(
        &self,
        history: &nightshift_domain::morning_read::History,
    ) -> Vec<Signaled> {
        let mut rows: Vec<Signaled> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for g in &history.groups {
            let s = match &g.owner {
                Owner::Item(label) => {
                    seen.push(label.clone());
                    self.signals(label)
                }
                Owner::Commit { .. } => Signals::default(),
            };
            rows.push(Signaled {
                evidence: s.evidence,
                parked: s.parked,
                snags: s.snags,
                sessions: s.sessions,
                group: g.clone(),
            });
        }
        for item in self.items() {
            if seen.contains(&item.label) {
                continue;
            }
            let s = self.signals(&item.label);
            if s.evidence == 0 && s.parked == 0 && s.snags == 0 {
                continue;
            }
            rows.push(Signaled {
                evidence: s.evidence,
                parked: s.parked,
                snags: s.snags,
                sessions: s.sessions,
                group: nightshift_domain::morning_read::Group {
                    lines: 0,
                    files: 0,
                    added: 0,
                    removed: 0,
                    commits: 0,
                    owner: Owner::Item(item.label.clone()),
                },
            });
        }
        rows
    }

    /// The commits the shift's agents built, each with the label of its item. Agents work side by
    /// side, so when a commit was made does not say what for.
    fn built(&self) -> Vec<(String, String)> {
        let shift = self.site.selected_shift().unwrap_or_default();
        let items = self.items();
        let mut all = Vec::new();
        for agent in agents::of(self.site, &shift) {
            let id = self.site.layout().agent_field(&agent, "item");
            let Some(item) = items.iter().find(|i| id.as_ref() == Some(&i.id)) else {
                continue;
            };
            match integration::parts(self.site, &agent) {
                Ok(parts) => all.extend(
                    parts
                        .into_iter()
                        .flat_map(|part| part.built)
                        .map(|commit| (commit, item.label.clone())),
                ),
                Err(why) => eprintln!("nightshift: the commits of {agent} were not read: {why}"),
            }
        }
        all
    }

    pub(super) fn review(&self) -> Section {
        if self.artifact() {
            return Some(vec![format!("- {REVIEW_ARTIFACT}")]);
        }
        if self.since.is_empty() {
            return None;
        }
        let targets = self.checkouts();
        let log: String = targets
            .iter()
            .filter_map(|target| {
                crate::checkout::git::said(
                    target,
                    &[
                        "log",
                        "--no-merges",
                        "--reverse",
                        "--since",
                        &self.since,
                        "--format=@@%x09%h%x09%ct%x09%s",
                        "--numstat",
                        "HEAD",
                    ],
                )
            })
            .collect();
        let history = if log.is_empty() {
            nightshift_domain::morning_read::History::default()
        } else {
            let built = self.built();
            let built_for = |hash: &str| {
                let of_it = built.iter().find(|(commit, _)| commit.starts_with(hash));
                of_it.map(|(_, label)| label.clone())
            };
            review(&self.marks, &built_for, &log)
        };
        let mut rows = self.review_rows(&history);
        if rows.is_empty() {
            return None;
        }
        order_review(&mut rows);
        let mut sec: Vec<String> = rows
            .iter()
            .take(3)
            .map(|row| self.review_line(row))
            .collect();
        // One range reads one repository alone.
        if let ([target], false) = (targets.as_slice(), history.first.is_empty()) {
            let parent = format!("{}^", history.first);
            let range = if crate::checkout::git::said(
                target,
                &["rev-parse", "--verify", "--quiet", &parent],
            )
            .is_some()
            {
                format!("{parent}..{}", history.last)
            } else {
                history.last.clone()
            };
            sec.push(format!("- Whole range: `git log --stat {range}`"));
        }
        some(sec)
    }

    /// One review row: who owns the change, its signals, and its files, lines and commits.
    pub(super) fn review_line(&self, row: &Signaled) -> String {
        let g = &row.group;
        let (display, signals) = match &g.owner {
            Owner::Item(label) => {
                let id = item_id_for(self.punch_text(), label);
                (
                    self.link(label, &id),
                    Self::review_signals(&self.signals(label)),
                )
            }
            Owner::Commit { hash, subject } => (format!("`{hash}` {subject}"), String::new()),
        };
        let ending = if matches!(g.owner, Owner::Item(_)) && g.commits == 0 {
            "no commits".to_owned()
        } else {
            format!(
                "{}, {} (+{}/-{}), {}",
                plural(g.files, "file"),
                plural(g.lines, "line"),
                g.added,
                g.removed,
                plural(g.commits, "commit")
            )
        };
        if signals.is_empty() {
            format!("- {display} {DASH} {ending}")
        } else {
            format!("- {display} {DASH} {signals}, {ending}")
        }
    }

    pub(super) fn interruptions(&self) -> Section {
        some(
            collapse_repeats(&log_lines(&self.log(), LogLines::Interruptions))
                .into_iter()
                .filter(|l| !l.is_empty())
                .map(|l| format!("- {l}"))
                .collect(),
        )
    }

    pub(super) fn parked_section(&self) -> Section {
        let mut sec = Vec::new();
        for item in self
            .items()
            .iter()
            .enumerate()
            .filter(|(nth, i)| {
                i.state == ItemState::Stopped && !item_is_closed(self.punch_text(), *nth)
            })
            .map(|(_, item)| item)
        {
            sec.push(format!(
                "- {} stopped at its hard budget without being done",
                item.label
            ));
            sec.push(
                "  - Default: it stays open work; reopen it with a new budget, narrow it, or drop it"
                    .to_owned(),
            );
        }
        let lot = crate::shift::shift_page::parking_entries(self.site)
            .or_else(|| self.site.path("parking-lot"));
        let folder = lot
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf);
        let mut entries = read(lot).unwrap_or_default();
        if let Some(folder) = folder {
            entries = crate::record::trail::moved(
                self.site,
                &entries,
                &folder,
                &crate::receipt::receipts::dir(self.site),
            );
        }
        for Parked {
            title,
            default,
            rollback,
        } in parked(&entries, REVIEW_DISPOSITIONS)
        {
            sec.push(format!("- {title}"));
            if !default.is_empty() {
                sec.push(format!("  - Default: {default}"));
            }
            if !rollback.is_empty() {
                sec.push(format!("  - Rollback: {rollback}"));
            }
        }
        some(sec)
    }

    pub(super) fn snags_section(&self) -> Section {
        let log = self.site.path("snag-log")?;
        let page = crate::receipt::receipts::dir(self.site);
        some(
            crate::record::snags::listed("", &log)
                .iter()
                .filter_map(|one| {
                    let filed = crate::record::snags::is_own_file(&one.file);
                    let (title, stands) = not_fixed(&one.finding, filed, &self.day)?;
                    let line = format!("- {title} {DASH} {stands}");
                    let from = one.file.parent().unwrap_or(&log);
                    Some(crate::record::trail::moved(self.site, &line, from, &page))
                })
                .collect(),
        )
    }
}
