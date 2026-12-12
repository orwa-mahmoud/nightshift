//! A receipt's file map: the files an item changed (from Git) or the outputs it declares (in an
//! artifact workspace), grouped by folder, folders collapsed when there are many.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Above this many files the map collapses folders.
pub const COLLAPSE: usize = 40;

/// What the map lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Git,
    Artifact,
}

/// One file: its path, Git status letter, the path it came from, lines added and deleted (`-`
/// for a binary file).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub path: String,
    pub status: String,
    pub old: String,
    pub add: String,
    pub del: String,
}

/// The output paths a receipt declares: link targets and code spans that look like paths,
/// outside the runtime's blocks and comments, deduplicated in byte order.
#[must_use]
pub fn outputs(receipt: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let (mut skip, mut comment) = (false, false);
    let scheme = |t: &str| {
        let mut c = t.chars();
        c.next().is_some_and(|f| f.is_ascii_lowercase())
            && t.find(':').is_some_and(|at| {
                t[..at]
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+.-".contains(c))
            })
    };
    for raw in receipt.split_terminator('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let block = |l: &str, open: bool| {
            let inner = l
                .strip_prefix(if open { "<!-- " } else { "<!-- /" })
                .and_then(|r| r.strip_suffix(" -->"));
            inner.is_some_and(|i| {
                i == "usage"
                    || i.strip_prefix("nightshift:").is_some_and(|n| {
                        !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                    })
            })
        };
        if skip {
            skip = !block(line, false);
            continue;
        }
        if block(line, true) {
            skip = true;
            continue;
        }
        if comment {
            comment = !line.contains("-->");
            continue;
        }
        if line.starts_with("<!--") {
            comment = !line.contains("-->");
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find("](") {
            let after = &rest[at + 2..];
            let Some(end) = after.find(')') else { break };
            if end == 0 {
                rest = &after[1..];
                continue;
            }
            let t = after[..end].split([' ', '\t']).next().unwrap_or("");
            rest = &after[end + 1..];
            if !(scheme(t) || t.starts_with('#') || crate::path_text::is_absolute(t)) {
                found.push(t.to_owned());
            }
        }
        let mut rest = line;
        while let Some(at) = rest.find('`') {
            let after = &rest[at + 1..];
            let Some(end) = after.find('`') else { break };
            if end == 0 {
                rest = &after[1..];
                continue;
            }
            let t = &after[..end];
            rest = &after[end + 1..];
            if t.contains([' ', '\t']) || scheme(t) || crate::path_text::is_absolute(t) {
                continue;
            }
            let ext = t.rsplit_once('.').is_some_and(|(_, e)| {
                !e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric())
            });
            if t.contains('/') || ext {
                found.push(t.to_owned());
            }
        }
    }
    let mut out: Vec<String> = found
        .into_iter()
        .map(|t| t.strip_prefix("./").map_or(t.clone(), str::to_owned))
        .filter(|t| !t.trim().is_empty())
        .filter(|t| {
            !(t == ".." || t.starts_with("../") || t.ends_with("/..") || t.contains("/../"))
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

fn counts(add: &str, del: &str) -> String {
    if add == "-" {
        "binary".to_owned()
    } else {
        format!("+{add} -{del}")
    }
}

fn grouped(rows: &[&Row], kind: Kind) -> Vec<String> {
    let mut split: Vec<(String, String, &Row)> = rows
        .iter()
        .map(|r| match r.path.rfind('/') {
            Some(at) => (r.path[..at].to_owned(), r.path[at + 1..].to_owned(), *r),
            None => (String::new(), r.path.clone(), *r),
        })
        .collect();
    let line_of = |d: &str, b: &str, r: &Row| {
        format!("{d}\t{b}\t{}\t{}\t{}\t{}", r.status, r.old, r.add, r.del)
    };
    split.sort_by(|a, b| {
        (&a.0, &a.1)
            .cmp(&(&b.0, &b.1))
            .then_with(|| line_of(&a.0, &a.1, a.2).cmp(&line_of(&b.0, &b.1, b.2)))
    });
    let mut out = Vec::new();
    let mut dir: Option<&str> = None;
    for (d, b, r) in &split {
        if dir != Some(d.as_str()) {
            dir = Some(d);
            out.push(if d.is_empty() {
                "./".to_owned()
            } else {
                format!("{d}/")
            });
        }
        out.push(match kind {
            Kind::Git => {
                let mut l = format!("  {} {b}  {}", r.status, counts(&r.add, &r.del));
                if !r.old.is_empty() {
                    put!(l, "  (from {})", r.old);
                }
                l
            }
            Kind::Artifact => format!("  {b}"),
        });
    }
    out
}

fn key_of(path: &str, depth: usize) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() - 1 < depth {
        return path.to_owned();
    }
    format!("{}/", parts[..depth].join("/"))
}

fn collapsed(rows: &[&Row], kind: Kind) -> Vec<String> {
    let mut depth = 3;
    while depth > 1 {
        let mut keys: Vec<String> = rows.iter().map(|r| key_of(&r.path, depth)).collect();
        keys.sort();
        keys.dedup();
        if keys.len() <= COLLAPSE {
            break;
        }
        depth -= 1;
    }
    let mut lines: Vec<(String, String)> = Vec::new();
    let mut folders: BTreeMap<String, (i64, i64, i64)> = BTreeMap::new();
    for r in rows {
        let k = key_of(&r.path, depth);
        if k.ends_with('/') {
            let e = folders.entry(k).or_default();
            e.0 += 1;
            if r.add != "-" {
                e.1 += r.add.parse::<i64>().unwrap_or(0);
                e.2 += r.del.parse::<i64>().unwrap_or(0);
            }
            continue;
        }
        let line = match kind {
            Kind::Git => {
                let mut l = format!("{} {}  {}", r.status, r.path, counts(&r.add, &r.del));
                if !r.old.is_empty() {
                    put!(l, "  (from {})", r.old);
                }
                l
            }
            Kind::Artifact => r.path.clone(),
        };
        lines.push((k, line));
    }
    for (k, (files, plus, minus)) in folders {
        let word = match (kind, files == 1) {
            (Kind::Git, true) => "file",
            (Kind::Git, false) => "files",
            (Kind::Artifact, true) => "output",
            (Kind::Artifact, false) => "outputs",
        };
        let line = if kind == Kind::Git {
            format!("{k}  {files} {word}  +{plus} -{minus}")
        } else {
            format!("{k}  {files} {word}")
        };
        lines.push((k, line));
    }
    lines.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| format!("{}\t{}", a.0, a.1).cmp(&format!("{}\t{}", b.0, b.1)))
    });
    lines.into_iter().map(|(_, l)| l).collect()
}

/// The map's body: a count line and the fenced listing.
#[must_use]
pub fn render(rows: &[Row], kind: Kind) -> String {
    let rows: Vec<&Row> = rows.iter().filter(|r| !r.path.is_empty()).collect();
    let n = rows.len();
    if n == 0 {
        return if kind == Kind::Git {
            "No files changed.\n"
        } else {
            "No outputs declared.\n"
        }
        .to_owned();
    }
    let lines = if n <= COLLAPSE {
        grouped(&rows, kind)
    } else {
        collapsed(&rows, kind)
    };
    let fold = n > COLLAPSE;
    let mut out = match kind {
        Kind::Git => {
            let (a, d) = rows
                .iter()
                .filter(|r| r.add != "-")
                .fold((0_i64, 0_i64), |(a, d), r| {
                    (
                        a + r.add.parse::<i64>().unwrap_or(0),
                        d + r.del.parse::<i64>().unwrap_or(0),
                    )
                });
            format!(
                "{n} {} changed, +{a} -{d}{}\n",
                if n == 1 { "file" } else { "files" },
                if fold { ", folders collapsed" } else { "" }
            )
        }
        Kind::Artifact => format!(
            "{n} {} declared{}\n",
            if n == 1 { "output" } else { "outputs" },
            if fold { ", folders collapsed" } else { "" }
        ),
    };
    out.push_str("\n```text\n");
    out.push_str(lines.join("\n").trim_end_matches('\n'));
    out.push_str("\n```\n");
    out
}

/// The map's summary line from a receipt's file map block.
#[must_use]
pub fn summary(text: &str) -> Option<String> {
    text.split_terminator('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .find_map(|l| {
            let counted = l.split_once(' ').is_some_and(|(n, rest)| {
                !n.is_empty()
                    && n.bytes().all(|b| b.is_ascii_digit())
                    && ["file ", "files ", "output ", "outputs "]
                        .iter()
                        .any(|w| rest.starts_with(w))
            });
            (counted
                || l == "No files changed."
                || l == "No outputs declared."
                || l.starts_with("unavailable — "))
            .then(|| l.to_owned())
        })
}

/// Join Git's name-status and numstat output, both `-z`, into rows.
#[must_use]
pub fn git_rows(names: &[u8], counts: &[u8]) -> Vec<Row> {
    let fields = |b: &[u8]| {
        b.split(|c| *c == 0)
            .map(|f| String::from_utf8_lossy(f).into_owned())
            .collect::<Vec<_>>()
    };
    let names = fields(names);
    let mut rows: Vec<Row> = Vec::new();
    let mut i = 0;
    while i < names.len() {
        let st = &names[i];
        if st.is_empty() {
            i += 1;
            continue;
        }
        let letter: String = st.chars().take(1).collect();
        if st.starts_with('R') || st.starts_with('C') {
            let (old, path) = (
                names.get(i + 1).cloned().unwrap_or_default(),
                names.get(i + 2).cloned().unwrap_or_default(),
            );
            rows.push(Row {
                path,
                status: letter,
                old,
                ..Row::default()
            });
            i += 3;
        } else {
            rows.push(Row {
                path: names.get(i + 1).cloned().unwrap_or_default(),
                status: letter,
                ..Row::default()
            });
            i += 2;
        }
    }
    let counts = fields(counts);
    let mut numbers: Vec<(String, String, String)> = Vec::new();
    let mut i = 0;
    while i < counts.len() {
        let rec = &counts[i];
        if rec.is_empty() {
            i += 1;
            continue;
        }
        let mut parts = rec.splitn(3, '\t');
        let (add, del, path) = (
            parts.next().unwrap_or("").to_owned(),
            parts.next().unwrap_or("").to_owned(),
            parts.next().unwrap_or("").to_owned(),
        );
        if path.is_empty() {
            numbers.push((counts.get(i + 2).cloned().unwrap_or_default(), add, del));
            i += 3;
        } else {
            numbers.push((path, add, del));
            i += 1;
        }
    }
    for r in &mut rows {
        let found = numbers.iter().rev().find(|(p, _, _)| *p == r.path);
        r.add = found.map_or("0".to_owned(), |f| f.1.clone());
        r.del = found.map_or("0".to_owned(), |f| f.2.clone());
    }
    rows
}
