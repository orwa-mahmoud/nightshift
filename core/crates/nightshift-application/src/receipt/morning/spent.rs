//! What the shift cost: its time, its tokens, and who worked it.

use crate::system::fs;
use std::path::PathBuf;

use nightshift_domain::session_words::{dim_label, duration, extra, scale};
use nightshift_domain::shift_records::Tokens;
use nightshift_domain::usage::field as usage_field;

use super::{ended_field, local, some, Page, Section, MIDDOT, NONE};
use crate::host::conversation_size;
use crate::host::usage;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::receipt::receipt_ledger::{overlap, session_data};
use crate::shift::shift_records;
use crate::shift::shift_spend;

impl Page<'_> {
    pub(super) fn session_host(&self) -> String {
        if self.site.path("session").is_some_and(|p| is_plain_file(&p)) {
            let host: String = shift_records::session_line(self.site, 5)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            if !host.is_empty() {
                return host;
            }
        }
        let host = ended_field(self.site, "host");
        if !host.is_empty() {
            return host;
        }
        self.recs
            .iter()
            .map(|r| r.f("host"))
            .rfind(|h| !h.is_empty())
            .unwrap_or("")
            .to_owned()
    }

    pub(super) fn ran_line(&self) -> String {
        if !is_plain_folder(&self.receipts) {
            return String::new();
        }
        let mut files: Vec<PathBuf> = fs::read_dir(&self.receipts)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| is_plain_file(p) && p.extension().is_some_and(|x| x == "md"))
            .filter(|p| {
                let n = p
                    .file_name()
                    .map_or_default(|n| n.to_string_lossy().into_owned());
                !(n == "README.md"
                    || n.starts_with("morning-")
                    || n.starts_with("x-")
                    || n.ends_with(".original.md")
                    || n == "shift-map.md"
                    || n == "architecture.md")
            })
            .collect();
        files.sort();
        let mut seen: Vec<String> = Vec::new();
        for f in files {
            for line in session_data(&f).unwrap_or_default().split('\n') {
                let host = nightshift_domain::session_words::ran_on(line);
                if line.is_empty() || host.is_empty() {
                    continue;
                }
                let piece = nightshift_domain::session_words::ran_words(&format!(
                    "{host}\t{}\n",
                    extra(line, "effort")
                ));
                if !piece.is_empty() && !seen.contains(&piece) {
                    seen.push(piece);
                }
            }
        }
        seen.join(", ")
    }

    pub(super) fn usage(&self) -> Section {
        let (start, last) = (self.marks.first()?.0, self.marks.last()?.0);
        let end = self.ended_epoch.unwrap_or(last).max(start);
        let mut sec = Vec::new();
        if shift_records::receipts(self.site, "duration") == "off" {
            sec.push("- Time: off".to_owned());
        } else {
            self.time_lines((start, end), &mut sec);
        }
        if shift_records::receipts(self.site, "usage") == "off" {
            sec.push("- Tokens: off".to_owned());
        } else {
            if let Some(tokens) = conversation_size::at_start(self.site) {
                sec.push(format!(
                    "- Started with: {} tokens already in the conversation",
                    scale(&tokens.to_string())
                ));
            }
            self.token_lines(&mut sec);
        }
        some(sec)
    }

    /// The span, working, paused (by reason) and wall time from `start` to `end`.
    fn time_lines(&self, (start, end): (i64, i64), sec: &mut Vec<String>) {
        let wall = end - start;
        let reasons: Vec<(String, i64)> = usage::pauses_by_reason(self.site, start, end)
            .unwrap_or_default()
            .split('\n')
            .filter_map(|l| {
                let (r, s) = l.split_once('\t')?;
                nightshift_domain::words::is_digits(s)
                    .then(|| (r.to_owned(), s.parse().unwrap_or(0)))
            })
            .collect();
        let paused: i64 = reasons.iter().map(|(_, s)| s).sum();
        let work = (wall - paused).max(0);
        sec.push(format!(
            "- Span: {} → {}",
            local(start).unwrap_or_default(),
            local(end).unwrap_or_default()
        ));
        sec.push(format!("- Working: {}", duration(&work.to_string())));
        if paused > 0 {
            sec.push(format!("- Paused: {}", duration(&paused.to_string())));
            for (reason, secs) in &reasons {
                sec.push(format!("  - {reason}: {}", duration(&secs.to_string())));
            }
        } else {
            sec.push(format!("- Paused: {NONE}"));
        }
        sec.push(format!("- Wall: {}", duration(&wall.to_string())));
    }

    /// The token table, the shift's agents counted with it, then the hosts and segments its own
    /// session ran on.
    fn token_lines(&self, sec: &mut Vec<String>) {
        let fields = usage::total(self.site).unwrap_or_default();
        let host = usage::hosts(self.site)
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| "unknown".to_owned());
        let segs = usage::segments(self.site);
        sec.push(String::new());
        sec.push("| Tokens | Amount |".to_owned());
        sec.push("| --- | ---: |".to_owned());
        let whole = self.receipts.parent().map_or_default(|dir| {
            shift_spend::whole(self.site.table(), dir).unwrap_or_else(|e| {
                eprintln!(
                    "ns: what the shift in {} spent could not be read: {e}",
                    dir.display()
                );
                Tokens::default()
            })
        });
        for (dim, spent) in whole.named() {
            let measured = spent > 0 || usage_field(&fields, dim).is_some_and(|v| !v.is_empty());
            let v = if measured {
                scale(&spent.to_string())
            } else {
                "unavailable".to_owned()
            };
            sec.push(format!("| {} | {v} |", dim_label(dim)));
        }
        sec.push(String::new());
        sec.push(ran_on(&host, segs));
    }
}

/// The line that names the hosts and models a shift ran on. A host whose model no reading names
/// stands by its own name.
fn ran_on(hosts: &str, segs: usize) -> String {
    let word = if segs == 1 { "segment" } else { "segments" };
    let first = hosts.split(' ').next().unwrap_or("");
    let named: Vec<&str> = hosts.split(';').map(str::trim).collect();
    format!(
        "{} {MIDDOT} {segs} {word}. {}",
        named.join("; "),
        overlap(first)
    )
}

#[cfg(test)]
mod tests {
    use super::{overlap, ran_on};

    #[test]
    fn a_host_without_a_model_leaves_no_gap_in_the_line() {
        let claude = overlap("claude");
        assert_eq!(
            ran_on("claude ; claude opus", 2),
            format!("claude; claude opus · 2 segments. {claude}")
        );
        assert_eq!(
            ran_on("claude ", 1),
            format!("claude · 1 segment. {claude}")
        );
    }
}
