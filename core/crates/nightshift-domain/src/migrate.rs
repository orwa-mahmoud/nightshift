//! Moving a workspace's state into the current layout, as pure logic: the plan's records, how an
//! owner reads them, the one-line offer Doctor and Setup make, and the rewriting of the relative
//! links and plain-text paths in a Markdown file whose files move.

use crate::words::counted;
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
    /// A new file for one snag a log held, and the text it holds.
    Snag(String, String),
    /// A filed shift's list, or a snag log, written again as the page that links to its decisions or
    /// snags, each of which has a file of its own.
    Page(String),
    /// A list kept in one file, `(file, new files)`, written as a contract and a file for each item. It
    /// goes once every line of it is in them.
    Split(String, Vec<String>),
    /// A contract of an earlier version, `(file, what it comes to)`, left with only the person's words:
    /// its gates and who works it go to files of their own, and Nightshift's own text goes.
    Contract(String, String),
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
    /// A record nothing could place, and why it stays: the old-records guide settles it.
    Unplaced(String),
    /// Something of the catalogs the project no longer keeps for itself, `(what, why)`: every project
    /// reads the same.
    Copied(String, String),
    /// Something of the catalogs that stays the project's own, `(what, why)`.
    Keeps(String, String),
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
            Self::Snag(a, _) => f(&["snag", a]),
            Self::Page(a) => f(&["page", a]),
            Self::Split(a, files) => {
                let mut parts = vec!["split", a];
                parts.extend(files.iter().map(String::as_str));
                f(&parts)
            }
            Self::Contract(a, b) => f(&["contract", a, b]),
            Self::Line(a, b, c) => f(&["line", a, b, c]),
            Self::Prune(a) => f(&["prune", a]),
            Self::Schema(a, b, c) => f(&["schema", a, b, c]),
            Self::Unknown(a) => f(&["unknown", a]),
            Self::Stray(a) => f(&["stray", a]),
            Self::Note(a) => f(&["note", a]),
            Self::Unplaced(a) => f(&["note", &format!("{a}; {OLD_RECORDS_GUIDE}")]),
            Self::Copied(a, b) => f(&["catalog", a, b]),
            Self::Keeps(a, b) => f(&["keeps", a, b]),
            Self::Marker(a, b) => f(&["marker", a, b]),
        }
    }

    /// Whether the record stops the run: a refusal or a conflict.
    #[must_use]
    pub fn blocks(&self) -> bool {
        matches!(self, Self::Refuse(_) | Self::Conflict(..))
    }

    /// Whether an apply writes, moves or removes something for the record.
    fn changes(&self) -> bool {
        !self.blocks()
            && !matches!(
                self,
                Self::State(_)
                    | Self::Leave(..)
                    | Self::Stays(..)
                    | Self::Unknown(_)
                    | Self::Stray(_)
                    | Self::Note(_)
                    | Self::Unplaced(_)
                    | Self::Keeps(..)
            )
    }
}

/// What a line that names a record nothing could place says last: the guide an agent settles it by.
pub const OLD_RECORDS_GUIDE: &str = "the old-records guide of the nightshift skill settles it";

/// Whether the page at `rel` is a snag log.
fn is_log(rel: &str) -> bool {
    rel.rsplit('/').next() == Some(crate::snag::LOG)
}

/// The line an owner reads for `r`; `None` for a record of what is there.
fn line(r: &Record) -> Option<String> {
    Some(match r {
        Record::State(_) => return None,
        Record::Refuse(why) => format!("refuse    {why}"),
        Record::Move(a, b) => format!("move      {a} -> {b}"),
        Record::Sort(a, b) => format!("sort      {a} -> {b}"),
        Record::Leave(a, b, how) if how == "same" => {
            format!("leave     {a} (the same content is already at {b})")
        }
        Record::Leave(a, b, _) => format!("leave     {a}/ (empty; {b}/ is already there)"),
        Record::Stays(a, b) => format!("stays     {a} ({b} is another file; {OLD_RECORDS_GUIDE})"),
        Record::Conflict(a, _, why) if !why.is_empty() => format!("conflict  {a} {why}"),
        Record::Conflict(a, b, _) => {
            format!("conflict  {a} and {b} are both there and differ; {OLD_RECORDS_GUIDE}")
        }
        Record::Rename(a, b, c) => format!("rename    {a}: {b} -> {c}"),
        Record::Drop(a, b, c) => {
            format!("drop      {a}: {b} (the same value is already under {c})")
        }
        Record::Retire(a, b) => format!("retire    {a}: {b} (no version reads it)"),
        Record::Link(a, b, c) | Record::Point(a, b, c) => format!("link      {a}: {b} -> {c}"),
        Record::Path(a, b, c) => format!("path      {a}: {b} -> {c}"),
        Record::Ignore(a, b) => format!("ignore    {a}: add {b}"),
        Record::Release(a) => {
            format!("ignore    {a}: remove the lines an unfinished apply added")
        }
        Record::Schema(a, _, c) => format!("schema    {a}: $schema -> {c}"),
        Record::Write(a, _) => format!("write     {a} (new)"),
        Record::Decision(a, _) => format!("decision  {a} (new)"),
        Record::Snag(a, _) => format!("snag      {a} (new)"),
        Record::Page(a) => {
            let held = if is_log(a) { "snags" } else { "decisions" };
            format!("page      {a} (written again: its {held} are in files of their own, and it links to them)")
        }
        Record::Split(a, files) => {
            let gap = "\n              ";
            format!("split     {a} -> {}", files.join(gap))
        }
        Record::Contract(a, b) => format!("contract  {a}: {b}"),
        Record::Line(a, b, c) => format!("line      {a}: {b} -> {c}"),
        Record::Prune(a) => format!("prune     {a}/ (left empty by the moves above)"),
        Record::Unknown(a) => format!("unknown   {a} (no Nightshift file has this name; left in place)"),
        Record::Stray(a) => format!("stray     {a} (an earlier Setup copied a template here and nothing reads it; left in place, safe to delete)"),
        Record::Note(a) => format!("note      {a}"),
        Record::Unplaced(a) => format!("note      {a}; {OLD_RECORDS_GUIDE}"),
        Record::Copied(a, b) => format!("catalog   {a}: {b}"),
        Record::Keeps(a, b) => format!("keeps     {a}: {b}"),
        Record::Marker(a, b) => format!("marker    state-version {a} -> {b}"),
    })
}

/// The plan as lines an owner reads, what it leaves for somebody to place last, then the verdict:
/// `apply` after the changes were made.
#[must_use]
pub fn render(plan: &[Record], apply: bool) -> String {
    let mut out = String::new();
    let is_left = |r: &&Record| matches!(r, Record::Unplaced(_) | Record::Stays(..));
    let (left, done): (Vec<&Record>, Vec<&Record>) = plan.iter().partition(is_left);
    let told: Vec<String> = done.into_iter().chain(left).filter_map(line).collect();
    // One page can hold the same link many times over.
    for same in told.chunk_by(|a, b| a == b) {
        match same {
            [one] => put!(out, "  {one}\n"),
            [first, ..] => put!(out, "  {first} ({} times)\n", same.len()),
            [] => {}
        }
    }
    let changes = plan.iter().any(Record::changes);
    let stays = plan.iter().any(|r| is_left(&r));
    let apart = apart(plan);
    if plan.iter().any(Record::blocks) {
        out.push_str("Refused - nothing was changed.\n");
    } else if !changes && stays {
        out.push_str(
            "Nothing was changed: every other file is where the current layout keeps it.\n",
        );
    } else if !changes {
        out.push_str("Every file is where the current layout keeps it; nothing to do.\n");
    } else if apply {
        put!(out, "Applied. No file was deleted or overwritten{apart}.\n");
    } else {
        put!(out, "Preview only - nothing was changed. Run it again with --apply to make these changes; no file is deleted or overwritten{apart}.\n");
    }
    out
}

/// What the promise that no file is deleted or overwritten leaves out: the lists `plan` writes again,
/// and those it writes as files of their own.
fn apart(plan: &[Record]) -> String {
    let page = |logs: bool| {
        plan.iter()
            .any(|r| matches!(r, Record::Page(a) if is_log(a) == logs))
    };
    let split = plan.iter().any(|r| matches!(r, Record::Split(..)));
    let copied = plan.iter().any(|r| matches!(r, Record::Copied(..)));
    let contract = plan.iter().any(|r| matches!(r, Record::Contract(..)));
    let said = [
        (
            page(false),
            "each list that becomes a page of links to its decisions",
        ),
        (
            page(true),
            "each snag log that becomes a page of links to its snags",
        ),
        (
            split,
            "each punch-list.md, which goes once its new files hold every line of it",
        ),
        (
            contract,
            "each contract, which keeps every word you wrote and leaves out Nightshift's own",
        ),
        (
            copied,
            "what this project kept of the catalogs that every project reads the same",
        ),
    ];
    let said: Vec<&str> = said.iter().filter(|(is, _)| *is).map(|(_, s)| *s).collect();
    if said.is_empty() {
        String::new()
    } else {
        format!(", apart from {}", said.join(", and "))
    }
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
    /// What it takes out of files that are already where the current layout keeps them; `None` when it
    /// moves files too.
    pub in_place: Option<InPlace>,
}

/// What a plan that moves no file takes out of the files it changes. Each reads well as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InPlace {
    /// The decisions and snags that lists hold.
    Entries,
    /// The gates and who works a list, which its contract holds, and any entries beside them.
    Contracts,
}

/// What so many `lists` and `logs` hold, in words.
fn held_in(lists: usize, logs: usize) -> String {
    [
        (lists, "the decisions of", "filed shift"),
        (logs, "the snags of", "log"),
    ]
    .iter()
    .filter(|(many, ..)| *many > 0)
    .map(|(many, held, holder)| format!("{held} {}", counted(*many, holder)))
    .collect::<Vec<_>>()
    .join(" and ")
}

/// What a plan does before all else: give what lists and logs hold, `held`, and what contracts hold places
/// of their own when that is all it does, or move the files.
fn opening(in_place: Option<InPlace>, held: &str, version: u32) -> String {
    let parts = "give the gates and who works a list places of their own";
    match in_place {
        Some(InPlace::Entries) => format!("give {held} files of their own"),
        Some(InPlace::Contracts) if held.is_empty() => parts.to_owned(),
        Some(InPlace::Contracts) => format!("{parts}, and {held} files of their own"),
        None => format!("move the state files into layout {version}"),
    }
}

/// So many record lines or files a plan writes, in words.
fn lines_written(count: usize) -> String {
    let holders = if count == 1 {
        "line or file"
    } else {
        "lines or files"
    };
    format!("; {count} record {holders} written")
}

/// The move a plan makes; `None` when the plan changes nothing.
#[must_use]
pub fn offer(plan: &[Record], command: &str, version: u32) -> Option<Offer> {
    let (mut moves, mut other, mut marker) = (Vec::new(), String::new(), String::new());
    // What goes without saying where there is none of it.
    let some = |n: usize, said: String| if n > 0 { said } else { String::new() };
    let (mut settings, mut links, mut paths, mut sorted, mut n) = (0, 0, 0, 0, 0);
    let (mut written, mut pruned, mut entries, mut split) = (0, 0, 0, 0);
    let mut contracts = 0;
    let (mut lists, mut logs) = (0, 0);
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
            Record::Decision(..) | Record::Snag(..) => entries += 1,
            Record::Page(a) if is_log(a) => logs += 1,
            Record::Page(..) => lists += 1,
            Record::Split(..) => split += 1,
            Record::Contract(..) => contracts += 1,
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
    let of_entries = entries + lists + logs;
    let in_place = if n == of_entries {
        Some(InPlace::Entries)
    } else {
        (contracts > 0 && n == of_entries + contracts + written).then_some(InPlace::Contracts)
    };
    let held = held_in(lists, logs);
    let mut out = opening(in_place, &held, version);
    if !moves.is_empty() {
        put!(out, ": {}", moves.join(", "));
    }
    out.push_str(&other);
    let beside = if in_place.is_some() { 0 } else { lists + logs };
    out.extend([
        some(
            settings,
            format!("; {} removed", counted(settings, "retired setting")),
        ),
        some(
            links,
            format!(
                "; {} written again so they still resolve",
                counted(links, "link")
            ),
        ),
        some(
            paths,
            format!("; {} written again", counted(paths, "plain-text path")),
        ),
        some(written, lines_written(written)),
        some(beside, format!("; {held} put into files of their own")),
        some(
            split,
            format!(
                "; {} written as a contract and a file for each item",
                counted(split, "punch list")
            ),
        ),
        some(
            contracts,
            format!(
                "; {} left with only your own words",
                counted(contracts, "contract")
            ),
        ),
        some(
            pruned,
            format!(
                "; {} the moves leave empty removed",
                counted(pruned, "folder")
            ),
        ),
        some(
            sorted,
            format!(
                "; {} moved into the catalog's folders",
                catalog_entries(sorted)
            ),
        ),
    ]);
    put!(
        out,
        "{marker}; no file is deleted or overwritten{}. Preview it with {command}, then run it again with --apply",
        apart(plan)
    );
    Some(Offer {
        text: out,
        in_place,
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
        assert_eq!(
            crate::path_text::relative("runs/a", "runs/b/x.md"),
            "../b/x.md"
        );
        assert_eq!(crate::path_text::relative("", "x.md"), "x.md");
    }
}
