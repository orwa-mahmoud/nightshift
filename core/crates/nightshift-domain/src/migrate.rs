//! Moving a workspace's state into the current layout, as pure logic: the plan's records, how an
//! owner reads them, the one-line offer Doctor and Setup make, and the rewriting of the relative
//! links and plain-text paths in a Markdown file whose files move.

use std::fmt::Write as _;

mod links;
mod whole;

pub(crate) use links::{encoded, parts, relative_path, spelled, split_frag, written};
pub use links::{Change, Links};
pub(crate) use whole::{ends_before, slashed, starts_after};
pub use whole::{ordered_homes, Whole};

/// One record of a migration plan, one line each, tab separated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    /// Where the workspace starts.
    State(String),
    /// The run cannot apply until this is resolved.
    Refuse(String),
    /// A rename onto an empty path.
    Move(String, String),
    /// A top-level catalog entry of the owner's that moves into the folder of its group.
    Sort(String, String),
    /// Already done: the same content (`same`) or an empty directory (`empty`) stays put.
    Leave(String, String, String),
    /// A private file of a clone whose place another file holds: it stays, and the rest moves.
    Stays(String, String),
    /// A destination that holds something else, with why when there is more to say.
    Conflict(String, String, String),
    /// A settings block that moves to its current name.
    Rename(String, String, String),
    /// An earlier block whose value is already under its current name.
    Drop(String, String, String),
    /// A setting no version reads any more.
    Retire(String, String),
    /// A relative link written again so it resolves.
    Link(String, String, String),
    /// A relative symbolic link, `(link, old target, new target)`, pointed at its target's new place.
    Point(String, String, String),
    /// A plain-text path in the punch list, parking lot or snag log.
    Path(String, String, String),
    /// A line the receipts repository needs to leave `run/` out.
    Ignore(String, String),
    /// The lines an apply cut short left in an ignore file, which keep every record out of Git.
    Release(String),
    /// A new file and the text it holds: an identity a plan's folder did not have yet.
    Write(String, String),
    /// A new file for one decision a filed shift's list held, and the text it holds.
    Decision(String, String),
    /// A filed shift's list written again as the page that links to its decisions, each of which
    /// has a file of its own.
    Page(String),
    /// One line of a file written again, `(file, old line, new line)`: a Git ignore line, a field of
    /// an agent's record or a row of a competition's record that names an old path or role.
    Line(String, String, String),
    /// A folder the moves above left empty, removed once nothing is in it.
    Prune(String),
    /// A `$schema` URL an earlier plugin wrote.
    Schema(String, String, String),
    /// Something that is not a Nightshift file, left in place.
    Unknown(String),
    /// A file an earlier plugin wrote by mistake, left in place.
    Stray(String),
    /// What the owner should know about a move.
    Note(String),
    /// The state-version written last.
    Marker(String, String),
}

impl Record {
    /// The record as one tab-separated line.
    #[must_use]
    pub fn line(&self) -> String {
        let f = |parts: &[&str]| parts.join("\t");
        match self {
            Self::State(v) => f(&["state", v]),
            Self::Refuse(r) => f(&["refuse", r]),
            Self::Move(a, b) => f(&["move", a, b]),
            Self::Sort(a, b) => f(&["sort", a, b]),
            Self::Leave(a, b, c) => f(&["leave", a, b, c]),
            Self::Stays(a, b) => f(&["stays", a, b]),
            Self::Conflict(a, b, c) if c.is_empty() => f(&["conflict", a, b]),
            Self::Conflict(a, b, c) => f(&["conflict", a, b, c]),
            Self::Rename(a, b, c) => f(&["rename", a, b, c]),
            Self::Drop(a, b, c) => f(&["drop", a, b, c]),
            Self::Retire(a, b) => f(&["retire", a, b]),
            Self::Link(a, b, c) => f(&["link", a, b, c]),
            Self::Point(a, b, c) => f(&["point", a, b, c]),
            Self::Path(a, b, c) => f(&["path", a, b, c]),
            Self::Ignore(a, b) => f(&["ignore", a, b]),
            Self::Release(a) => f(&["release", a]),
            Self::Write(a, _) => f(&["write", a]),
            Self::Decision(a, _) => f(&["decision", a]),
            Self::Page(a) => f(&["page", a]),
            Self::Line(a, b, c) => f(&["line", a, b, c]),
            Self::Prune(a) => f(&["prune", a]),
            Self::Schema(a, b, c) => f(&["schema", a, b, c]),
            Self::Unknown(a) => f(&["unknown", a]),
            Self::Stray(a) => f(&["stray", a]),
            Self::Note(a) => f(&["note", a]),
            Self::Marker(a, b) => f(&["marker", a, b]),
        }
    }

    /// Whether the record stops the run: a refusal or a conflict.
    #[must_use]
    pub fn blocks(&self) -> bool {
        matches!(self, Self::Refuse(_) | Self::Conflict(..))
    }
}

/// The plan as lines an owner reads, then the verdict: `apply` after the changes were made.
#[must_use]
pub fn render(plan: &[Record], apply: bool) -> String {
    let mut out = String::new();
    let (mut n, mut stopped, mut stays) = (0, false, false);
    for r in plan {
        match r {
            Record::State(_) => {}
            Record::Refuse(why) => {
                put!(out, "  refuse    {why}\n");
                stopped = true;
            }
            Record::Move(a, b) => {
                put!(out, "  move      {a} -> {b}\n");
                n += 1;
            }
            Record::Sort(a, b) => {
                put!(out, "  sort      {a} -> {b}\n");
                n += 1;
            }
            Record::Leave(a, b, how) if how == "same" => {
                put!(out, "  leave     {a} (the same content is already at {b})\n");
            }
            Record::Leave(a, b, _) => put!(out, "  leave     {a}/ (empty; {b}/ is already there)\n"),
            Record::Stays(a, b) => {
                put!(out, "  stays     {a} ({b} is another file - keep one by hand, then run this again)\n");
                stays = true;
            }
            Record::Conflict(a, _, why) if !why.is_empty() => {
                put!(out, "  conflict  {a} {why}\n");
                stopped = true;
            }
            Record::Conflict(a, b, _) => {
                put!(out, "  conflict  {a} and {b} are both there and differ - keep one by hand\n");
                stopped = true;
            }
            Record::Rename(a, b, c) => {
                put!(out, "  rename    {a}: {b} -> {c}\n");
                n += 1;
            }
            Record::Drop(a, b, c) => {
                put!(out, "  drop      {a}: {b} (the same value is already under {c})\n");
                n += 1;
            }
            Record::Retire(a, b) => {
                put!(out, "  retire    {a}: {b} (no version reads it)\n");
                n += 1;
            }
            Record::Link(a, b, c) | Record::Point(a, b, c) => {
                put!(out, "  link      {a}: {b} -> {c}\n");
                n += 1;
            }
            Record::Path(a, b, c) => {
                put!(out, "  path      {a}: {b} -> {c}\n");
                n += 1;
            }
            Record::Ignore(a, b) => {
                put!(out, "  ignore    {a}: add {b}\n");
                n += 1;
            }
            Record::Release(a) => {
                put!(out, "  ignore    {a}: remove the lines an unfinished apply added\n");
                n += 1;
            }
            Record::Schema(a, _, c) => {
                put!(out, "  schema    {a}: $schema -> {c}\n");
                n += 1;
            }
            Record::Write(a, _) => {
                put!(out, "  write     {a} (new)\n");
                n += 1;
            }
            Record::Decision(a, _) => {
                put!(out, "  decision  {a} (new)\n");
                n += 1;
            }
            Record::Page(a) => {
                put!(out, "  page      {a} (written again: its decisions are in files of their own, and it links to them)\n");
                n += 1;
            }
            Record::Line(a, b, c) => {
                put!(out, "  line      {a}: {b} -> {c}\n");
                n += 1;
            }
            Record::Prune(a) => {
                put!(out, "  prune     {a}/ (left empty by the moves above)\n");
                n += 1;
            }
            Record::Unknown(a) => put!(out, "  unknown   {a} (no Nightshift file has this name; left in place)\n"),
            Record::Stray(a) => put!(out, "  stray     {a} (an earlier Setup copied a template here and nothing reads it; left in place, safe to delete)\n"),
            Record::Note(a) => put!(out, "  note      {a}\n"),
            Record::Marker(a, b) => {
                put!(out, "  marker    state-version {a} -> {b}\n");
                n += 1;
            }
        }
    }
    let apart = but_pages(plan);
    if stopped {
        out.push_str("Refused - nothing was changed.\n");
    } else if n == 0 && stays {
        out.push_str(
            "Nothing was changed: every other file is where the current layout keeps it.\n",
        );
    } else if n == 0 {
        out.push_str("Every file is where the current layout keeps it; nothing to do.\n");
    } else if apply {
        put!(out, "Applied. No file was deleted or overwritten{apart}.\n");
    } else {
        put!(out, "Preview only - nothing was changed. Run it again with --apply to make these changes; no file is deleted or overwritten{apart}.\n");
    }
    out
}

/// What the promise that no file is overwritten leaves out: the lists `plan` writes again.
fn but_pages(plan: &[Record]) -> &'static str {
    if plan.iter().any(|r| matches!(r, Record::Page(_))) {
        ", apart from each list that becomes a page of links to its decisions"
    } else {
        ""
    }
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// So many entries of the catalog, in words.
fn catalog_entries(count: usize) -> String {
    if count == 1 {
        "1 catalog entry".to_owned()
    } else {
        format!("{count} catalog entries")
    }
}

/// What a plan does, as Doctor and Setup offer it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// In one line, ending with the command that previews it.
    pub text: String,
    /// Whether all it does is give the decisions of filed shifts files of their own, so every file
    /// is where the current layout keeps it.
    pub only_decisions: bool,
}

/// The move a plan makes; `None` when the plan changes nothing.
#[must_use]
pub fn offer(plan: &[Record], command: &str, version: u32) -> Option<Offer> {
    let (mut moves, mut other, mut marker) = (Vec::new(), String::new(), String::new());
    let (mut settings, mut links, mut paths, mut sorted, mut n) = (0, 0, 0, 0, 0);
    let (mut written, mut pruned, mut decisions, mut pages) = (0, 0, 0, 0);
    for r in plan {
        match r {
            Record::Move(a, b) => moves.push(format!("{a} -> {b}")),
            Record::Sort(..) => sorted += 1,
            Record::Rename(a, b, c) => put!(other, "; {a} {b} -> {c}"),
            Record::Drop(..) | Record::Retire(..) => settings += 1,
            Record::Link(..) | Record::Point(..) => links += 1,
            Record::Path(..) => paths += 1,
            Record::Ignore(a, b) => put!(other, "; {a} leaves {b} out"),
            Record::Write(..) | Record::Line(..) | Record::Release(..) => written += 1,
            Record::Decision(..) => decisions += 1,
            Record::Page(..) => pages += 1,
            Record::Prune(..) => pruned += 1,
            Record::Schema(a, _, c) => put!(other, "; {a} $schema -> {c}"),
            Record::Marker(a, b) => marker = format!("; state-version {a} -> {b}"),
            _ => continue,
        }
        n += 1;
    }
    if n == 0 {
        return None;
    }
    let only_decisions = n == decisions + pages;
    let of_shifts = format!("the decisions of {}", plural(pages, "filed shift"));
    let mut out = if only_decisions {
        format!("give {of_shifts} files of their own")
    } else {
        format!("move the state files into layout {version}")
    };
    if !moves.is_empty() {
        put!(out, ": {}", moves.join(", "));
    }
    out.push_str(&other);
    if settings > 0 {
        put!(out, "; {} removed", plural(settings, "retired setting"));
    }
    if links > 0 {
        put!(
            out,
            "; {} written again so they still resolve",
            plural(links, "link")
        );
    }
    if paths > 0 {
        put!(out, "; {} written again", plural(paths, "plain-text path"));
    }
    if written > 0 {
        let what = if written == 1 {
            "line or file"
        } else {
            "lines or files"
        };
        put!(out, "; {written} record {what} written");
    }
    if pages > 0 && !only_decisions {
        put!(out, "; {of_shifts} put into files of their own");
    }
    if pruned > 0 {
        put!(
            out,
            "; {} the moves leave empty removed",
            plural(pruned, "folder")
        );
    }
    if sorted > 0 {
        put!(
            out,
            "; {} moved into the catalog's folders",
            catalog_entries(sorted)
        );
    }
    put!(
        out,
        "{marker}; no file is deleted or overwritten{}. Preview it with {command}, then run it again with --apply",
        but_pages(plan)
    );
    Some(Offer {
        text: out,
        only_decisions,
    })
}

/// A path relative to the state directory, from `path` written against `base`.
#[must_use]
pub fn resolve(base: &str, path: &str) -> String {
    let joined = if base.is_empty() {
        path.to_owned()
    } else {
        format!("{base}/{path}")
    };
    let mut out: Vec<&str> = Vec::new();
    for seg in joined.split('/') {
        match seg {
            "" | "." => {}
            ".." if out.last().is_some_and(|l| *l != "..") => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    out.join("/")
}

/// Where `path` is once `moves` are made: itself, or the new home of it or of a folder above it.
#[must_use]
pub fn carried(moves: &[(String, String)], path: &str) -> String {
    let find = |p: &str| moves.iter().find(|(a, _)| a == p).map(|(_, b)| b.clone());
    if let Some(to) = find(path) {
        return to;
    }
    let mut q = path;
    while let Some(cut) = q.rfind('/') {
        q = &q[..cut];
        if let Some(to) = find(q) {
            return format!("{to}{}", &path[q.len()..]);
        }
    }
    path.to_owned()
}

/// `to` relative to `from`, both relative to the state directory; `to` may climb out of it.
#[must_use]
pub fn relative(from: &str, to: &str) -> String {
    let fp: Vec<&str> = if from.is_empty() {
        Vec::new()
    } else {
        from.split('/').collect()
    };
    let tp: Vec<&str> = to.split('/').collect();
    let mut common = 0;
    while common < fp.len() && common < tp.len() && fp[common] == tp[common] && tp[common] != ".." {
        common += 1;
    }
    let mut out = "../".repeat(fp.len() - common);
    out.push_str(&tp[common..].join("/"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_resolve_carry_and_relate() {
        assert_eq!(resolve("a/b", "../c/./d"), "a/c/d");
        assert_eq!(resolve("", "../x"), "../x");
        let moves = vec![("old".to_owned(), "new/place".to_owned())];
        assert_eq!(carried(&moves, "old/f.md"), "new/place/f.md");
        assert_eq!(carried(&moves, "older"), "older");
        assert_eq!(relative("runs/a", "runs/b/x.md"), "../b/x.md");
        assert_eq!(relative("", "x.md"), "x.md");
    }
}
