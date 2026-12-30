//! The morning page on the shift itself: where it worked, what it made and which rules it ran under.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use nightshift_domain::morning_read::{gate_commands, log_lines, LogLines};
use nightshift_domain::punch::count_boxes;

use super::{
    has_diverged, join_sorted, read, some, Page, PolicyKind, Section, DASH, NONE, NO_POLICY,
    POLICY_MALFORMED,
};
use crate::project::state_dir::is_plain_folder;
use crate::rules::policy_view;

/// What a shift-log line of tools added to a worker's list says on the page: the tools, then the
/// host whose worker got them; the line's own words after its opening when it says them otherwise.
fn tools_added(line: &str) -> String {
    let opening = "tools added for a worker on the ";
    let said = line
        .find(opening)
        .map_or(line, |i| &line[i + opening.len()..]);
    let named = said.split_once(" host: ").and_then(|(host, rest)| {
        let (tools, _) = rest.split_once(", which it cannot run without")?;
        Some(format!("{tools} for the {host} host"))
    });
    named.unwrap_or_else(|| said.to_owned())
}

impl Page<'_> {
    fn worktree_lines(&self, sec: &mut Vec<String>) {
        for c in crate::checkout::checkouts::recorded(self.site).unwrap_or_default() {
            let w = c.worktree;
            if !w.path.holds_folder() || w.checkout.as_os_str().is_empty() {
                continue;
            }
            let (branch, checkout) = (&w.branch, w.checkout.display());
            let short_base: String = w.base.chars().take(7).collect();
            let place = if c.repository.is_empty() {
                String::new()
            } else {
                format!("{}: ", c.repository)
            };
            sec.push(format!(
                "- Isolation: {place}worktree, branch {branch} from {short_base}"
            ));
            let stat =
                crate::checkout::git::said(&w.checkout, &["diff", "--shortstat", &w.base, branch])
                    .unwrap_or_default();
            let stat = stat.trim_end_matches('\n').trim_start_matches(' ');
            sec.push(format!(
                "- Branch: {place}{}",
                if stat.is_empty() { "no changes" } else { stat }
            ));
            sec.push(format!(
                "- Merge: git -C \"{checkout}\" merge {}{branch}",
                if has_diverged(&w.checkout, branch) {
                    "--no-ff "
                } else {
                    "--ff-only "
                }
            ));
        }
    }

    /// The checkouts the shift works in, one for each repository.
    pub(super) fn checkouts(&self) -> Vec<PathBuf> {
        crate::checkout::checkouts::worked(self.site)
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.worktree.path)
            .collect()
    }

    pub(super) fn log(&self) -> String {
        crate::shift::shift_log::text(self.site)
    }

    pub(super) fn shift(&self) -> Section {
        let mut sec = Vec::new();
        let field = |sec: &mut Vec<String>, k: &str, v: &str| {
            if !v.is_empty() {
                sec.push(format!("- {k}: {v}"));
            }
        };
        field(&mut sec, "Shift", &self.policy.shift_id);
        let ran = self.ran_line();
        let host = if ran.is_empty() {
            self.session_host()
        } else {
            ran
        };
        field(&mut sec, "Host", &host);
        let target = self.target().map_or_default(|t| t.display().to_string());
        field(&mut sec, "Work target", &target);
        self.worktree_lines(&mut sec);
        field(&mut sec, "Started", &self.started);
        field(&mut sec, "Ended", &self.ended);
        field(&mut sec, "Ending", self.ending);
        if let Some(text) = &self.punch {
            let (ticked, open, stopped) = (
                count_boxes(text, 'x'),
                count_boxes(text, ' '),
                count_boxes(text, '-'),
            );
            sec.push(if stopped > 0 {
                format!(
                    "- Items: {ticked} ticked, {open} open, {stopped} stopped at their hard budget"
                )
            } else {
                format!("- Items: {ticked} ticked, {open} open")
            });
        } else {
            sec.push("- Items: 0 ticked, 0 open".to_owned());
        }
        for line in log_lines(&self.log(), LogLines::ListChanges) {
            let shown = line
                .find("punch list changed: ")
                .map_or(line.as_str(), |i| &line[i + "punch list changed: ".len()..]);
            sec.push(format!("- List changed: {shown}"));
        }
        for line in log_lines(&self.log(), LogLines::ToolsAdded) {
            sec.push(format!("- Tools added: {}", tools_added(&line)));
        }
        if self.artifact() {
            sec.push(format!("- Receipts: {}", self.receipt_count()));
        } else if let Some(n) = self.commit_count() {
            sec.push(format!("- Commits: {n}"));
        }
        if let Some(files) = read(self.site.path("shift-map"))
            .and_then(|t| nightshift_domain::file_map::summary(&t))
            .filter(|s| !s.is_empty())
        {
            sec.push(format!("- Files: {files} ([shift-map.md](./shift-map.md))"));
        }
        self.policy_lines(&mut sec);
        some(sec)
    }

    fn receipt_count(&self) -> usize {
        if !is_plain_folder(&self.receipts) {
            return 0;
        }
        fs::read_dir(&self.receipts)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_type()
                    .is_ok_and(nightshift_domain::ports::files::Kind::is_file)
                    && !e.file_name().to_string_lossy().starts_with('.')
            })
            .count()
    }

    fn commit_count(&self) -> Option<String> {
        if self.since.is_empty() {
            return None;
        }
        let targets = self.checkouts();
        if targets.is_empty() {
            return None;
        }
        let mut count = 0_u64;
        for target in targets {
            let n = crate::checkout::git::said(
                &target,
                &["rev-list", "--count", "--since", &self.since, "HEAD"],
            )?;
            count += n.trim().parse::<u64>().ok()?;
        }
        Some(count.to_string())
    }

    fn policy_lines(&self, sec: &mut Vec<String>) {
        let (defaults, bad) = policy_view::defaults(self.site);
        let profile = if bad || defaults.profile.is_empty() {
            "fast".to_owned()
        } else {
            defaults.profile.trim_matches('"').to_owned()
        };
        let (level, chosen) = self.setting("verificationLevel");
        let (tooling, _) = self.setting("toolingPolicy");
        sec.push(format!(
            "- Policy: profile {profile}, verification {level}, tooling {tooling}"
        ));
        let mut allow: Vec<String> = self
            .policy
            .allowances
            .iter()
            .enumerate()
            .map(|(i, a)| format!("{a}\u{1f}{i}"))
            .collect();
        allow.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        for a in allow {
            sec.push(format!(
                "- Allowance: {}",
                a.split('\u{1f}').next().unwrap_or("")
            ));
        }
        let findings = || self.recs.iter().filter(|r| !r.lifecycle());
        let verified = join_sorted(
            findings()
                .filter(|r| r.f("ladder") == "verified-after-change")
                .map(|r| r.f("source").to_owned())
                .collect(),
        );
        let gates = join_sorted(gate_commands(self.punch_text()));
        let owner = chosen == "one-shift";
        if !owner && !gates.is_empty() {
            sec.push(format!("- Gates: {gates} (punch list)"));
        }
        sec.push(if !verified.is_empty() {
            format!("- Verified: {verified}")
        } else if owner {
            format!("- Verified: none {DASH} verification level {level} (owner)")
        } else if self.policy.kind == PolicyKind::Malformed {
            format!("- Verified: none {DASH} {POLICY_MALFORMED}")
        } else {
            format!("- Verified: none {DASH} {NO_POLICY}")
        });
        sec.push(if level == "none" && owner && !gates.is_empty() {
            format!("- Disabled by owner: {gates}")
        } else {
            format!("- Disabled by owner: {NONE}")
        });
        let unavailable = join_sorted(
            findings()
                .filter(|r| matches!(r.f("status"), "unavailable" | "unsupported" | "unmeasured"))
                .map(|r| r.f("source").to_owned())
                .collect(),
        );
        sec.push(format!(
            "- Unavailable: {}",
            if unavailable.is_empty() {
                NONE
            } else {
                &unavailable
            }
        ));
    }
}
