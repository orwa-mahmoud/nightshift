//! The morning page's comparison sections: the baselines, what changed against them, what was
//! fixed, and what the shift could not check.

use super::{
    cell, evidence_compare, get, join_sorted, md_cell, short, some, Page, Rec, Section, Value,
    DASH, NONE,
};

impl Page<'_> {
    /// The baseline records, ordered by id then position.
    pub(super) fn baselines(&self) -> Vec<&Rec> {
        let mut b: Vec<(String, usize)> = self
            .recs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.f("domain") == "baseline")
            .map(|(i, r)| (format!("{}\u{1f}{i}", r.f("id")), i))
            .collect();
        b.sort_by(|x, y| x.0.as_bytes().cmp(y.0.as_bytes()));
        b.into_iter().map(|(_, i)| &self.recs[i]).collect()
    }

    pub(super) fn baseline(&self) -> Section {
        let or = |a: &str, b: &str| {
            if a.is_empty() {
                b.to_owned()
            } else {
                a.to_owned()
            }
        };
        some(
            self.baselines()
                .into_iter()
                .map(|r| {
                    let class = or(r.detail("sourceClass"), r.f("sourceClass"));
                    let cmd = or(r.detail("command"), r.f("source"));
                    let env = or(&short(r.detail("environmentDigest")), NONE);
                    let raw = or(&short(&or(r.detail("rawDigest"), r.f("rawDigest"))), NONE);
                    let scope = or(&or(r.detail("scope"), r.f("scope")), NONE);
                    format!(
                        "- {}: {class} `{cmd}` {DASH} env {env} raw {raw} ({scope})",
                        r.f("id")
                    )
                })
                .collect(),
        )
    }

    /// Every baseline scored: one row per finding id, first seen first, and the selected debt
    /// each comparison still has outstanding.
    pub(super) fn compared(&self, baselines: &[&Rec]) -> (Vec<[String; 5]>, Vec<String>) {
        let mut rows: Vec<[String; 5]> = Vec::new();
        let mut debt: Vec<String> = Vec::new();
        for b in baselines {
            let Ok(c) = evidence_compare::run(self.site, b.f("id")) else {
                continue;
            };
            let Ok(doc) = serde_json::from_str::<Value>(&c.json()) else {
                continue;
            };
            for d in get(get(&doc, "summary"), "selectedDebtOutstanding")
                .as_array()
                .into_iter()
                .flatten()
            {
                debt.push(match d {
                    Value::String(s) => s.clone(),
                    other => nightshift_domain::json::compact(other),
                });
            }
            for row in get(&doc, "rows")
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r.is_object())
            {
                let id = cell(get(row, "id"));
                if rows.iter().any(|r| r[0] == id) {
                    continue;
                }
                let sources = match get(row, "sources") {
                    Value::Array(a) => a.iter().map(cell).collect::<Vec<_>>().join(", "),
                    other => cell(other),
                };
                rows.push([
                    id,
                    cell(get(row, "class")),
                    cell(get(row, "digest")),
                    sources,
                    cell(get(row, "locator")),
                ]);
            }
        }
        (rows, debt)
    }

    pub(super) fn changed(&self, regressions_only: bool) -> Section {
        let baselines = self.baselines();
        if baselines.is_empty() {
            return None;
        }
        let (rows, debt) = self.compared(&baselines);
        let shown = |r: &[String; 5]| !regressions_only || r[1] == "regressed";
        let mut sec = vec![
            "| ID | Class | Digest | Sources | Locator |".to_owned(),
            "| --- | --- | --- | --- | --- |".to_owned(),
        ];
        let mut ids: Vec<&String> = rows.iter().filter(|r| shown(r)).map(|r| &r[0]).collect();
        ids.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        ids.dedup();
        if ids.is_empty() {
            sec.push(format!("| {DASH} | {DASH} | {DASH} | {DASH} | empty |"));
        }
        for id in ids {
            if let Some(r) = rows.iter().find(|r| &r[0] == id) {
                sec.push(format!(
                    "| {} | {} | {} | {} | {} |",
                    md_cell(&r[0]),
                    md_cell(&r[1]),
                    md_cell(&short(&r[2])),
                    md_cell(&r[3]),
                    md_cell(&r[4])
                ));
            }
        }
        sec.push(String::new());
        let counts: Vec<String> = [
            "new",
            "cleared",
            "unchanged",
            "regressed",
            "unavailable",
            "rejected-duplicate",
            "parked",
            "human-only",
        ]
        .iter()
        .map(|c| {
            let n = rows.iter().filter(|r| shown(r) && r[1] == *c).count();
            format!("{c} {n}")
        })
        .collect();
        sec.push(format!("Summary: {}", counts.join(", ")));
        let debt = join_sorted(debt);
        if !debt.is_empty() {
            sec.push(format!("Selected debt outstanding: {debt}"));
        }
        self.fixed_lines(&mut sec);
        some(sec)
    }

    /// One line per finding fixed tonight: its fix, where it was verified and its digest.
    pub(super) fn fixed_lines(&self, sec: &mut Vec<String>) {
        let mut fixed: Vec<&str> = self
            .recs
            .iter()
            .filter(|r| !r.lifecycle() && r.f("status") == "fixed")
            .map(|r| r.f("id"))
            .collect();
        fixed.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        fixed.dedup();
        if !fixed.is_empty() {
            sec.push(String::new());
        }
        let joiner = format!(" {DASH} ");
        for id in fixed {
            let Some(r) = self
                .recs
                .iter()
                .rfind(|r| !r.lifecycle() && r.f("id") == id)
            else {
                continue;
            };
            let fix = if r.f("fix").is_empty() {
                NONE
            } else {
                r.f("fix")
            };
            let loc = [r.f("verificationLocator"), r.f("locator"), NONE]
                .into_iter()
                .find(|s| !s.is_empty())
                .unwrap_or(NONE);
            let dig = short(r.f("digest"));
            let dig = if dig.is_empty() { NONE.to_owned() } else { dig };
            sec.push(format!("- {id}: {fix}{joiner}{loc}{joiner}{dig}"));
        }
    }

    pub(super) fn unsupported(&self) -> Section {
        let mut ids: Vec<&str> = self
            .recs
            .iter()
            .filter(|r| {
                !r.lifecycle()
                    && matches!(r.f("status"), "human-only" | "unsupported" | "unmeasured")
            })
            .map(|r| r.f("id"))
            .collect();
        ids.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        ids.dedup();
        let joiner = format!(" {DASH} ");
        some(
            ids.into_iter()
                .filter(|id| !id.is_empty())
                .filter_map(|id| {
                    let r = self.recs.iter().rfind(|r| r.f("id") == id)?;
                    let loc = if r.f("locator").is_empty() {
                        NONE
                    } else {
                        r.f("locator")
                    };
                    Some(format!("- {id}: {}{joiner}{loc}", r.f("status")))
                })
                .collect(),
        )
    }
}
