//! Moving a workspace's state into the current layout, as pure logic: the plan's records, how an
//! owner reads them, the one-line offer Doctor and Setup make, and the rewriting of the relative
//! links and plain-text paths in a Markdown file whose files move.

use std::fmt::Write as _;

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
    /// A link to a file this plan moves, written to its new place.
    Relink(String, String, String),
    /// A plain-text path in the punch list, parking lot or snag log.
    Path(String, String, String),
    /// A line the receipts repository needs to leave `run/` out.
    Ignore(String, String),
    /// A new file and the text it holds: an identity a plan's folder did not have yet.
    Write(String, String),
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
            Self::Conflict(a, b, c) if c.is_empty() => f(&["conflict", a, b]),
            Self::Conflict(a, b, c) => f(&["conflict", a, b, c]),
            Self::Rename(a, b, c) => f(&["rename", a, b, c]),
            Self::Drop(a, b, c) => f(&["drop", a, b, c]),
            Self::Retire(a, b) => f(&["retire", a, b]),
            Self::Link(a, b, c) => f(&["link", a, b, c]),
            Self::Relink(a, b, c) => f(&["relink", a, b, c]),
            Self::Path(a, b, c) => f(&["path", a, b, c]),
            Self::Ignore(a, b) => f(&["ignore", a, b]),
            Self::Write(a, _) => f(&["write", a]),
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
    let (mut n, mut stopped) = (0, false);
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
            Record::Link(a, b, c) | Record::Relink(a, b, c) => {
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
            Record::Schema(a, _, c) => {
                put!(out, "  schema    {a}: $schema -> {c}\n");
                n += 1;
            }
            Record::Write(a, _) => {
                put!(out, "  write     {a} (new)\n");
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
    out.push_str(if stopped {
        "Refused - nothing was changed.\n"
    } else if n == 0 {
        "Every file is where the current layout keeps it; nothing to do.\n"
    } else if apply {
        "Applied. No file was deleted or overwritten.\n"
    } else {
        "Preview only - nothing was changed. Run it again with --apply to make these changes; no file is deleted or overwritten.\n"
    });
    out
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// The move a plan makes, in one line for Doctor and Setup, ending with the command that previews
/// it; `None` when the plan changes nothing.
#[must_use]
pub fn offer(plan: &[Record], command: &str, version: u32) -> Option<String> {
    let (mut moves, mut other, mut marker) = (Vec::new(), String::new(), String::new());
    let (mut settings, mut links, mut paths, mut sorted, mut n) = (0, 0, 0, 0, 0);
    let (mut written, mut pruned) = (0, 0);
    for r in plan {
        match r {
            Record::Move(a, b) => moves.push(format!("{a} -> {b}")),
            Record::Sort(..) => sorted += 1,
            Record::Rename(a, b, c) => put!(other, "; {a} {b} -> {c}"),
            Record::Drop(..) | Record::Retire(..) => settings += 1,
            Record::Link(..) | Record::Relink(..) => links += 1,
            Record::Path(..) => paths += 1,
            Record::Ignore(a, b) => put!(other, "; {a} leaves {b} out"),
            Record::Write(..) | Record::Line(..) => written += 1,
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
    let mut out = format!("move the state files into layout {version}");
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
    if pruned > 0 {
        put!(
            out,
            "; {} the moves leave empty removed",
            plural(pruned, "folder")
        );
    }
    if sorted > 0 {
        let entries = if sorted == 1 {
            "1 catalog entry".to_owned()
        } else {
            format!("{sorted} catalog entries")
        };
        put!(out, "; {entries} moved into the catalog's folders");
    }
    put!(
        out,
        "{marker}; no file is deleted or overwritten. Preview it with {command}, then run it again with --apply"
    );
    Some(out)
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

/// What a link rewrite is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Report each link and plain-text path it would change.
    Plan,
    /// The file with those changed.
    Apply,
    /// The file with every relative link written as the state path it names once each file is in
    /// its current place, so copies written from different folders compare equal.
    Canon,
}

/// One change a plan reports: a link target, or an old path written as plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Link(String, String),
    Plain(String, String),
}

/// The rewrite of one Markdown file.
pub struct Links<'a> {
    /// Whether a path relative to the state directory exists once every move is made.
    pub exists: &'a dyn Fn(&str) -> bool,
    /// `(old, new)`; a folder carries everything beneath it.
    pub moves: &'a [(String, String)],
    /// The folder the file sits in once the moves are made; empty for the top.
    pub dir: String,
    /// The folders the file may have sat in when its links were written, its own first.
    pub olds: Vec<String>,
    pub mode: Mode,
    /// Whether old paths written as plain text are carried too: the punch list, the parking lot
    /// and the snag log.
    pub textpaths: bool,
}

fn split_frag(target: &str) -> (&str, &str) {
    target
        .find('#')
        .map_or((target, ""), |at| (&target[..at], &target[at..]))
}

fn has_scheme(path: &str) -> bool {
    let mut c = path.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic())
        && path.find(':').is_some_and(|at| {
            path[1..at]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
        })
}

fn path_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_./#-".contains(c)
}

/// The token without a sentence's trailing period; `..` keeps its dots.
fn trim_dot(token: &str) -> &str {
    let b = token.as_bytes();
    let mut n = b.len();
    while n > 0 && b[n - 1] == b'.' && (n == 1 || b[n - 2] != b'.') {
        n -= 1;
    }
    &token[..n]
}

/// The closing parenthesis of a link target that `](` at `i` opens.
fn link_close(chars: &[char], i: usize) -> Option<usize> {
    if chars[i] != ']' || chars.get(i + 1) != Some(&'(') {
        return None;
    }
    close_paren(chars, i + 1)
}

/// The end of a `](...)` target that opens at `open` (the index of `(`), balancing parentheses.
fn close_paren(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 1;
    let mut stop = open + 1;
    while stop < chars.len() {
        match chars[stop] {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(stop);
                }
            }
            _ => {}
        }
        stop += 1;
    }
    None
}

impl Links<'_> {
    fn repoint(&self, target: &str, changes: &mut Vec<Change>) -> String {
        let (path, frag) = split_frag(target);
        if path.is_empty() || has_scheme(path) || crate::path_text::is_absolute(path) {
            return target.to_owned();
        }
        let (path, slash) = path.strip_suffix('/').map_or((path, ""), |p| (p, "/"));
        if self.mode == Mode::Canon {
            return format!(
                "{}{slash}{frag}",
                carried(self.moves, &resolve(&self.dir, path))
            );
        }
        if (self.exists)(&resolve(&self.dir, path)) {
            return target.to_owned();
        }
        for old in &self.olds {
            let now = carried(self.moves, &resolve(old, path));
            if (self.exists)(&now) {
                let new = format!("{}{slash}{frag}", relative(&self.dir, &now));
                if self.mode == Mode::Plan {
                    changes.push(Change::Link(target.to_owned(), new.clone()));
                }
                return new;
            }
        }
        target.to_owned()
    }

    fn is_path(&self, token: &str) -> bool {
        let (path, _) = split_frag(token);
        if matches!(path, "" | "." | "..") {
            return false;
        }
        self.moves.iter().any(|(a, _)| a == path)
            || path.contains('/')
            || [
                ".md", ".jsonl", ".json", ".log", ".tsv", ".txt", ".yml", ".yaml",
            ]
            .iter()
            .any(|s| path.ends_with(s))
    }

    fn plain_repoint(&self, token: &str, changes: &mut Vec<Change>) -> String {
        let (path, frag) = split_frag(token);
        if matches!(path, "" | "." | "..")
            || has_scheme(path)
            || crate::path_text::is_absolute(path)
        {
            return token.to_owned();
        }
        if (self.exists)(&resolve(&self.dir, path)) {
            return token.to_owned();
        }
        for old in &self.olds {
            let then = resolve(old, path);
            let now = carried(self.moves, &then);
            if now != then && (self.exists)(&now) {
                let rel = format!("{}{frag}", relative(&self.dir, &now));
                if rel.is_empty() || rel == token {
                    return token.to_owned();
                }
                if self.mode == Mode::Plan {
                    changes.push(Change::Plain(token.to_owned(), rel.clone()));
                }
                return rel;
            }
        }
        token.to_owned()
    }

    fn plain_line(&self, line: &str, changes: &mut Vec<Change>) -> String {
        if !self.textpaths || self.mode == Mode::Canon {
            return line.to_owned();
        }
        let chars: Vec<char> = line.chars().collect();
        let (mut out, mut i) = (String::new(), 0);
        while i < chars.len() {
            if let Some(stop) = link_close(&chars, i) {
                out.extend(&chars[i..=stop]);
                i = stop + 1;
                continue;
            }
            if let Some(stop) = self.plain_path(&chars, i, &mut out, changes) {
                i = stop;
                continue;
            }
            out.push(chars[i]);
            i += 1;
        }
        out
    }

    /// A path word that starts at `i`, written repointed into `out`; where it ends, or `None`
    /// when no path starts there.
    fn plain_path(
        &self,
        chars: &[char],
        i: usize,
        out: &mut String,
        changes: &mut Vec<Change>,
    ) -> Option<usize> {
        if (i > 0 && path_char(chars[i - 1])) || !path_char(chars[i]) {
            return None;
        }
        let mut stop = i;
        while stop < chars.len() && path_char(chars[stop]) {
            stop += 1;
        }
        let raw: String = chars[i..stop].iter().collect();
        let trimmed = trim_dot(&raw);
        if !self.is_path(trimmed) {
            return None;
        }
        out.push_str(&self.plain_repoint(trimmed, changes));
        out.push_str(&raw[trimmed.len()..]);
        Some(stop)
    }

    fn rewrite(&self, line: &str, changes: &mut Vec<Change>) -> String {
        // Only an inline link, `](target)`, is repointed; a line without one comes back as it is.
        if !line.contains("](") {
            return line.to_owned();
        }
        let chars: Vec<char> = line.chars().collect();
        let (mut out, mut i) = (String::new(), 0);
        while i < chars.len() {
            let ch = chars[i];
            if ch == '`' {
                let mut tick = i + 1;
                while tick < chars.len() && chars[tick] != '`' {
                    tick += 1;
                }
                out.extend(&chars[i..=tick.min(chars.len() - 1)]);
                i = tick + 1;
                continue;
            }
            if let Some(stop) = link_close(&chars, i) {
                let target: String = chars[i + 2..stop].iter().collect();
                put!(out, "]({})", self.repoint(&target, changes));
                i = stop + 1;
                continue;
            }
            out.push(ch);
            i += 1;
        }
        out
    }

    /// A reference definition, `[label]: target "title"`, split as `(head, target, tail)`.
    fn reference(line: &str) -> Option<(&str, &str, &str)> {
        let lead = line.len() - line.trim_start_matches([' ', '\t']).len();
        let rest = line[lead..].strip_prefix('[')?;
        let close = rest.find(']')?;
        let after = rest[close + 1..].strip_prefix(':')?;
        let gap = after.len() - after.trim_start_matches([' ', '\t']).len();
        let target = &after[gap..];
        if target.is_empty() || target.starts_with([' ', '\t']) {
            return None;
        }
        let head_len = line.len() - target.len();
        let cut = target
            .find([' ', '\t', '\n', '\r', '\u{b}', '\u{c}'])
            .unwrap_or(target.len());
        Some((&line[..head_len], &target[..cut], &target[cut..]))
    }

    /// The file rewritten, and the changes a plan reports.
    #[must_use]
    pub fn run(&self, text: &str) -> (String, Vec<Change>) {
        let (mut out, mut changes, mut fence) = (String::new(), Vec::new(), false);
        let body = text.strip_suffix('\n').unwrap_or(text);
        let lines: Vec<&str> = if text.is_empty() {
            Vec::new()
        } else {
            body.split('\n').collect()
        };
        for line in lines {
            let trimmed = line.trim_start_matches([' ', '\t', '\r', '\u{b}', '\u{c}']);
            let rewritten = if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                fence = !fence;
                line.to_owned()
            } else if fence {
                line.to_owned()
            } else if let Some((head, target, tail)) = Self::reference(line) {
                format!(
                    "{}{}{}",
                    self.plain_line(head, &mut changes),
                    self.repoint(target, &mut changes),
                    self.plain_line(tail, &mut changes)
                )
            } else {
                let linked = self.rewrite(line, &mut changes);
                self.plain_line(&linked, &mut changes)
            };
            out.push_str(&rewritten);
            out.push('\n');
        }
        (out, changes)
    }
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

    #[test]
    fn a_link_that_no_longer_resolves_is_carried() {
        let moves = vec![("receipts".to_owned(), "runs/n/receipts".to_owned())];
        let exists = |p: &str| p == "runs/n/receipts/a.md";
        let links = Links {
            exists: &exists,
            moves: &moves,
            dir: "runs/n".into(),
            olds: vec!["runs/n".into(), String::new()],
            mode: Mode::Plan,
            textpaths: true,
        };
        let (out, changes) = links.run(
            "See [a](receipts/a.md) and `x](y)`.\n```\n[b](receipts/a.md)\n```\nreceipts/a.md.\n",
        );
        assert_eq!(
            out,
            "See [a](receipts/a.md) and `x](y)`.\n```\n[b](receipts/a.md)\n```\nreceipts/a.md.\n"
        );
        assert!(changes.is_empty(), "{changes:?}");
        let (_, changes) = links.run("[a](../../receipts/a.md)\n");
        assert_eq!(
            changes,
            vec![Change::Link(
                "../../receipts/a.md".into(),
                "receipts/a.md".into()
            )]
        );
    }
}
