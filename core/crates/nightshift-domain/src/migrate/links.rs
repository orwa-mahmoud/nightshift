//! Rewriting the relative links and plain-text paths of one Markdown file whose own place, or whose
//! targets' places, a migration moves.

use super::{carried, resolve, Whole};
use crate::layout::{
    AGENTS_FOLDER, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER, LAYOUT_3_SHIFTS_FOLDER,
    RUNTIME_FOLDER, SHIFTS_FOLDER,
};
use crate::path_text::is_absolute;
use crate::path_text::relative;
use crate::url_text::{percent_decoded, percent_encoded};

/// The prefix a path written from the project's folder carries.
const FROM_PROJECT: &str = ".nightshift/";
/// The extensions of the files Nightshift keeps, which mark a word as a file's name.
const RECORD_EXTENSIONS: [&str; 8] = [
    ".md", ".jsonl", ".json", ".log", ".tsv", ".txt", ".yml", ".yaml",
];
/// The HTML attributes that hold a link.
const LINK_ATTRIBUTES: [&str; 2] = ["href", "src"];

/// One change a rewrite makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A link target, written for its file's new place.
    Link(String, String),
    /// A path written as plain text.
    Plain(String, String),
    /// A link that opened before the moves and that no place holds after them; left as it is.
    Lost(String),
}

/// The rewrite of one Markdown file. Every path is relative to the state directory.
pub struct Links<'a> {
    /// Whether something is at a path before any move.
    pub was: &'a dyn Fn(&str) -> bool,
    /// Whether something is at a path once every move is made.
    pub exists: &'a dyn Fn(&str) -> bool,
    /// The moves this migration makes, `(old, new)`; a folder carries everything beneath it.
    pub made: &'a [(String, String)],
    /// Those moves and every earlier place of a record, for a link an earlier move already broke.
    pub moves: &'a [(String, String)],
    /// The folder the file sits in before the moves; empty for the top.
    pub from: String,
    /// The folder the file sits in once the moves are made.
    pub dir: String,
    /// The folders the file may have sat in when its links were written, for a link that opens
    /// from neither.
    pub olds: Vec<String>,
    /// Write each relative link as the state path it names once each file is in its current
    /// place, so copies written from different folders compare equal.
    pub canon: bool,
    /// Whether paths written as plain text are carried too: the punch list, the parking lot and
    /// the snag log.
    pub textpaths: bool,
    /// The project's own folders, for a link written whole, from the top of the disk.
    pub whole: Whole<'a>,
}

/// Where a path leads once the moves are made.
enum Lead {
    /// Nothing to change: it opens as written, or never opened.
    Same,
    To(String),
    Lost,
}

/// The places a state path written with the folder names of layout 3 may have now: with the current
/// names in it, and, for a record every shift shares, out of the folder of the shifts.
fn by_current_names(path: &str) -> Vec<String> {
    let parts: Vec<&str> = path.split('/').collect();
    let mut named = Vec::with_capacity(parts.len());
    let mut i = 0;
    while i < parts.len() {
        match parts[i] {
            // `archive/<shift>/runs/<shift>/`: a filed shift is its archive folder itself.
            LAYOUT_3_SHIFTS_FOLDER if i > 0 && parts.get(i + 1) == Some(&parts[i - 1]) => i += 1,
            LAYOUT_3_SHIFTS_FOLDER if i == 0 => named.push(SHIFTS_FOLDER),
            LAYOUT_3_RUNTIME_FOLDER => named.push(RUNTIME_FOLDER),
            LAYOUT_3_AGENTS_FOLDER => named.push(AGENTS_FOLDER),
            other => named.push(other),
        }
        i += 1;
    }
    let mut out = vec![named.join("/")];
    if parts[0] == LAYOUT_3_SHIFTS_FOLDER && parts.len() == 2 {
        out.push(parts[1].to_owned());
    }
    out.retain(|now| now != path);
    out
}

pub(crate) fn split_frag(target: &str) -> (&str, &str) {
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

/// Whether a link's path is one to look at: relative, and not empty.
pub(crate) fn relative_path(path: &str) -> bool {
    !path.is_empty() && !has_scheme(path) && !is_absolute(path)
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

/// `to` from the folder `dir`, as a link writes it; `.` for the folder itself.
pub(crate) fn written(dir: &str, to: &str, slash: &str) -> String {
    let rel = relative(dir, to);
    let rel = rel.trim_end_matches('/');
    if rel.is_empty() {
        format!(".{slash}")
    } else {
        format!("{rel}{slash}")
    }
}

/// The path a link's text spells once its backslash escapes, its `&amp;` and its `%XX` escapes are
/// read; `None` when it spells itself.
pub(crate) fn spelled(path: &str) -> Option<String> {
    let mut plain = String::with_capacity(path.len());
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(next) if c == '\\' && next.is_ascii_punctuation() => {}
            _ => plain.push(c),
        }
        if c == '\\' {
            if let Some(next) = chars.next_if(char::is_ascii_punctuation) {
                plain.push(next);
            }
        }
    }
    let plain = plain.replace("&amp;", "&");
    let read = percent_decoded(&plain).unwrap_or(plain);
    (read != path).then_some(read)
}

/// `path` with each of its names percent-encoded.
pub(crate) fn encoded(path: &str) -> String {
    path.split('/')
        .map(percent_encoded)
        .collect::<Vec<_>>()
        .join("/")
}

/// A link target taken apart: what stands before its path, the path with any `#` part, and what
/// follows it, a closing `>` and a title included.
pub(crate) fn parts(raw: &str) -> (&str, &str, &str) {
    let lead = raw.len() - raw.trim_start().len();
    let body = &raw[lead..];
    if let Some(end) = body.strip_prefix('<').and_then(|b| b.find('>')) {
        let (from, to) = (lead + 1, lead + 1 + end);
        return (&raw[..from], &raw[from..to], &raw[to..]);
    }
    let title = body
        .char_indices()
        .filter(|(_, c)| c.is_whitespace())
        .find(|(at, _)| {
            let rest = body[*at..].trim_start();
            rest.is_empty() || rest.starts_with(['"', '\'', '('])
        })
        .map_or(body.len(), |(at, _)| at);
    (&raw[..lead], &body[..title], &body[title..])
}

/// The index of the closing quote of a title that opens at `open`.
fn title_end(chars: &[char], open: usize) -> Option<usize> {
    let mut i = open + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 1,
            c if c == chars[open] => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// The end of a `](...)` target that opens at `open` (the index of `(`), balancing parentheses and
/// passing over an angle-bracketed path and a quoted title.
fn close_paren(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 1;
    let mut i = open + 1;
    while chars.get(i).is_some_and(|c| c.is_whitespace()) {
        i += 1;
    }
    if chars.get(i) == Some(&'<') {
        if let Some(end) = chars[i..].iter().position(|c| *c == '>') {
            i += end;
        }
    }
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 1,
            '"' | '\'' if chars[i - 1].is_whitespace() => {
                i = title_end(chars, i).unwrap_or(i);
            }
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The value of an `href="..."` or `src='...'` that starts at `i`, as the range it fills.
fn attribute(chars: &[char], i: usize) -> Option<(usize, usize)> {
    if i > 0 && !chars[i - 1].is_whitespace() {
        return None;
    }
    let name = LINK_ATTRIBUTES.iter().find(|a| {
        a.chars()
            .enumerate()
            .all(|(n, c)| chars.get(i + n).is_some_and(|g| g.eq_ignore_ascii_case(&c)))
    })?;
    let mut at = i + name.len();
    let blank = |at: &mut usize| {
        while chars.get(*at).is_some_and(|c| c.is_whitespace()) {
            *at += 1;
        }
    };
    blank(&mut at);
    if chars.get(at) != Some(&'=') {
        return None;
    }
    at += 1;
    blank(&mut at);
    let quote = chars.get(at).filter(|q| matches!(q, '"' | '\''))?;
    let end = chars[at + 1..].iter().position(|c| c == quote)?;
    Some((at + 1, at + 1 + end))
}

/// The target of the link that starts at `i`, as the range it fills: an inline link's, or an HTML
/// attribute's.
fn link_at(chars: &[char], i: usize) -> Option<(usize, usize)> {
    if chars[i] == ']' && chars.get(i + 1) == Some(&'(') {
        return close_paren(chars, i + 1).map(|stop| (i + 2, stop));
    }
    attribute(chars, i)
}

/// Where the code span that opens at `i` ends, after its closing backticks; `None` when the line
/// never closes it, so its backticks are text.
fn code_span(chars: &[char], i: usize) -> Option<usize> {
    let ticks = |at: usize| chars[at..].iter().take_while(|c| **c == '`').count();
    let open = ticks(i);
    let mut at = i + open;
    while at < chars.len() {
        let run = ticks(at);
        if run == open {
            return Some(at + run);
        }
        at += run.max(1);
    }
    None
}

/// The fence a line opens or closes: its character and its length.
fn fence_of(line: &str) -> Option<(char, usize)> {
    let line = line.trim_start();
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let len = line.chars().take_while(|c| *c == mark).count();
    (len >= 3).then_some((mark, len))
}

/// Whether a word of prose is written as a path: it names a record's file, ends in `/`, starts at
/// `./` or `../`, or is several folders deep. `run/usage` in prose may be two words, so two bare
/// names are a path only when `quoted`.
fn reads_as_path(token: &str, quoted: bool) -> bool {
    let (path, _) = split_frag(token);
    if matches!(path, "" | "." | "..") {
        return false;
    }
    let slashes = path.matches('/').count();
    path.ends_with('/')
        || path.starts_with("./")
        || path.starts_with("../")
        || RECORD_EXTENSIONS.iter().any(|e| path.ends_with(e))
        || slashes > 1
        || (slashes == 1 && quoted)
}

impl Links<'_> {
    /// Where `path`, as the file writes it, leads once the moves are made: to what it opened from
    /// the file's place before them, else to what an earlier move carried away from it.
    fn lead(&self, path: &str) -> Lead {
        let here = resolve(&self.dir, path);
        let then = resolve(&self.from, path);
        if (self.was)(&then) {
            let now = carried(self.made, &then);
            return match now {
                now if now == here => Lead::Same,
                now if (self.exists)(&now) => Lead::To(now),
                _ => Lead::Lost,
            };
        }
        if (self.exists)(&here) {
            return Lead::Same;
        }
        self.olds
            .iter()
            .map(|old| carried(self.moves, &resolve(old, path)))
            .chain(
                self.olds
                    .iter()
                    .flat_map(|old| by_current_names(&resolve(old, path))),
            )
            .find(|now| (self.exists)(now))
            .map_or(Lead::Same, Lead::To)
    }

    /// A link target's path, with any `#` part, written for the file's new place.
    fn repoint(&self, target: &str, changes: &mut Vec<Change>) -> String {
        let (path, frag) = split_frag(target);
        if !relative_path(path) {
            return self.repoint_whole(target, (path, frag), changes);
        }
        let (path, slash) = path.strip_suffix('/').map_or((path, ""), |p| (p, "/"));
        if self.canon {
            return format!(
                "{}{slash}{frag}",
                carried(self.moves, &resolve(&self.dir, path))
            );
        }
        let spelled = spelled(path).filter(|p| relative_path(p));
        let mut lost = false;
        for (read, encode) in
            std::iter::once((path, false)).chain(spelled.as_deref().map(|p| (p, true)))
        {
            match self.lead(read) {
                Lead::Same => {}
                Lead::Lost => lost = true,
                Lead::To(now) => {
                    let new = written(&self.dir, &now, slash);
                    let spaced = new.contains(char::is_whitespace) && !path.contains(' ');
                    let new = if encode || spaced { encoded(&new) } else { new };
                    let new = format!("{new}{frag}");
                    changes.push(Change::Link(target.to_owned(), new.clone()));
                    return new;
                }
            }
        }
        if lost {
            changes.push(Change::Lost(target.to_owned()));
        }
        target.to_owned()
    }

    /// A link target written whole into a place of this project that moves, written as every link
    /// between records is: from its own file's folder.
    fn repoint_whole(
        &self,
        target: &str,
        (path, frag): (&str, &str),
        changes: &mut Vec<Change>,
    ) -> String {
        let spelled = spelled(path);
        let read = spelled.as_deref().unwrap_or(path);
        let moved = self.whole.inside(read).and_then(|i| self.whole.carried(&i));
        let Some(now) = moved.filter(|_| !self.canon) else {
            return target.to_owned();
        };
        let slash = if read.ends_with('/') { "/" } else { "" };
        let new = written(&self.dir, now.trim_end_matches('/'), slash);
        let new = if spelled.is_some() {
            encoded(&new)
        } else {
            new
        };
        let new = format!("{new}{frag}");
        changes.push(Change::Link(target.to_owned(), new.clone()));
        new
    }

    /// The target of a link as it is written between its brackets, its path repointed and its
    /// angle brackets and title kept.
    fn repoint_target(&self, raw: &str, changes: &mut Vec<Change>) -> String {
        let (lead, path, tail) = parts(raw);
        format!("{lead}{}{tail}", self.repoint(path, changes))
    }

    /// A path written as plain text, for the file's new place; one written from the top of the
    /// state folder, or from the project, stays written from there.
    fn plain_repoint(&self, token: &str, changes: &mut Vec<Change>) -> String {
        let (path, frag) = split_frag(token);
        if !relative_path(path) {
            return token.to_owned();
        }
        let (path, slash) = path.strip_suffix('/').map_or((path, ""), |p| (p, "/"));
        let named = |p: &str| p.rsplit('/').next().unwrap_or_default().to_owned();
        let new = match self.lead_plain(path) {
            // A file's name alone, where the file goes by another now, is a word about it.
            Some(new) if slash.is_empty() && !path.contains('/') && named(&new) != path => {
                return token.to_owned()
            }
            Some(new) => format!("{new}{slash}{frag}"),
            None => return token.to_owned(),
        };
        changes.push(Change::Plain(token.to_owned(), new.clone()));
        new
    }

    fn lead_plain(&self, path: &str) -> Option<String> {
        if (self.was)(&resolve(&self.from, path)) {
            return match self.lead(path) {
                Lead::To(now) => Some(written(&self.dir, &now, "")),
                Lead::Same | Lead::Lost => None,
            };
        }
        let (prefix, top) = path
            .strip_prefix(FROM_PROJECT)
            .map_or(("", path), |top| (FROM_PROJECT, top));
        if !path.starts_with("../") && (self.was)(&resolve("", top)) {
            let then = resolve("", top);
            let now = carried(self.made, &then);
            let found = now != then && (self.exists)(&now);
            // A bare file name is no path from the top; it is written from its own file's folder.
            return found.then(|| {
                if path.contains('/') {
                    format!("{prefix}{now}")
                } else {
                    written(&self.dir, &now, "")
                }
            });
        }
        // A bare file name names the file wherever it is kept.
        if !path.contains('/') {
            return None;
        }
        match self.lead(path) {
            Lead::To(now) => Some(written(&self.dir, &now, "")),
            Lead::Same | Lead::Lost => None,
        }
    }

    fn plain_line(&self, line: &str, changes: &mut Vec<Change>) -> String {
        if !self.textpaths || self.canon {
            return line.to_owned();
        }
        let chars: Vec<char> = line.chars().collect();
        let (mut out, mut i) = (String::new(), 0);
        while i < chars.len() {
            if let Some((_, stop)) = link_at(&chars, i) {
                out.extend(&chars[i..=stop]);
                i = stop + 1;
            } else if let Some(stop) = self.plain_path(&chars, i, &mut out, changes) {
                i = stop;
            } else {
                out.push(chars[i]);
                i += 1;
            }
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
        let quoted = i > 0
            && matches!(chars[i - 1], '`' | '"' | '\'')
            && chars.get(stop) == Some(&chars[i - 1]);
        if !reads_as_path(trimmed, quoted) {
            return None;
        }
        out.push_str(&self.plain_repoint(trimmed, changes));
        out.push_str(&raw[trimmed.len()..]);
        Some(stop)
    }

    /// A line with every link in it repointed; what stands in a code span is text.
    fn rewrite(&self, line: &str, changes: &mut Vec<Change>) -> String {
        if !line.contains("](") && !line.contains('=') {
            // Neither an inline link nor an HTML attribute.
            return line.to_owned();
        }
        let chars: Vec<char> = line.chars().collect();
        let (mut out, mut i) = (String::new(), 0);
        while i < chars.len() {
            if chars[i] == '`' {
                let ticks = chars[i..].iter().take_while(|c| **c == '`').count();
                let stop = code_span(&chars, i).unwrap_or(i + ticks);
                out.extend(&chars[i..stop]);
                i = stop;
            } else if let Some((start, stop)) = link_at(&chars, i) {
                let target: String = chars[start..stop].iter().collect();
                out.extend(&chars[i..start]);
                out.push_str(&self.repoint_target(&target, changes));
                i = stop;
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }
        out
    }

    /// A reference definition, `[label]: target "title"`, split as `(head, target, tail)`.
    fn reference(line: &str) -> Option<(&str, &str, &str)> {
        let lead = line.len() - line.trim_start_matches([' ', '\t']).len();
        let rest = line[lead..].strip_prefix('[')?;
        let close = rest.find(']')?;
        let after = rest[close + 1..].strip_prefix(':')?;
        let target = after.trim_start_matches([' ', '\t']);
        if target.is_empty() {
            return None;
        }
        let head = line.len() - target.len();
        if target.starts_with('<') {
            let (lead, path, tail) = parts(target);
            let at = head + lead.len();
            return Some((&line[..at], path, tail));
        }
        let cut = target.find(char::is_whitespace).unwrap_or(target.len());
        let title = target[cut..].trim();
        // Words after the target that are no title make the line prose.
        (title.is_empty() || title.starts_with(['"', '\'', '(']))
            .then(|| (&line[..head], &target[..cut], &target[cut..]))
    }

    fn line(&self, line: &str, changes: &mut Vec<Change>) -> String {
        if let Some((head, target, tail)) = Self::reference(line) {
            return format!(
                "{}{}{}",
                self.plain_line(head, changes),
                self.repoint(target, changes),
                self.plain_line(tail, changes)
            );
        }
        let linked = self.rewrite(line, changes);
        self.plain_line(&linked, changes)
    }

    /// The file rewritten, line for line, and the changes made to it.
    #[must_use]
    pub fn run(&self, text: &str) -> (String, Vec<Change>) {
        let (mut out, mut changes) = (Vec::new(), Vec::new());
        let mut open: Option<(char, usize)> = None;
        for line in text.split('\n') {
            match (open, fence_of(line)) {
                (None, None) => {
                    out.push(self.line(line, &mut changes));
                    continue;
                }
                (None, found) => open = found,
                (Some((mark, len)), Some((m, l))) if m == mark && l >= len => open = None,
                (Some(_), _) => {}
            }
            out.push(line.to_owned());
        }
        (out.join("\n"), changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rewrite of `text`, a file moving from `from` to `dir` while `made` is done.
    fn moved(
        text: &str,
        (from, dir): (&str, &str),
        made: &[(&str, &str)],
        before: &[&str],
    ) -> (String, Vec<Change>) {
        let made: Vec<(String, String)> = made
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect();
        let was = |p: &str| {
            before
                .iter()
                .any(|b| *b == p || b.starts_with(&format!("{p}/")))
        };
        let after: Vec<String> = before.iter().map(|p| carried(&made, p)).collect();
        let exists = |p: &str| {
            after
                .iter()
                .any(|a| a == p || a.starts_with(&format!("{p}/")))
        };
        Links {
            was: &was,
            exists: &exists,
            made: &made,
            moves: &made,
            from: from.to_owned(),
            dir: dir.to_owned(),
            olds: vec![dir.to_owned(), from.to_owned()],
            canon: false,
            textpaths: true,
            whole: NOWHERE,
        }
        .run(text)
    }

    /// A project whose folder no link names.
    const NOWHERE: Whole<'static> = Whole {
        homes: &[],
        home: "",
        moves: &[],
    };

    const NIGHT: [(&str, &str); 2] = [
        ("runs/night/run", "shifts/night/runtime"),
        ("runs/night", "shifts/night"),
    ];
    const RECORDS: [&str; 5] = [
        "runs/night/run/usage/a.tsv",
        "runs/night/run/evidence/my log.txt",
        "runs/night/run/shift-log.md",
        "runs/night/punch-list.md",
        "inbox/keep.md",
    ];

    fn night(text: &str) -> String {
        moved(text, ("runs/night", "shifts/night"), &NIGHT, &RECORDS).0
    }

    #[test]
    fn words_of_prose_are_never_paths() {
        for prose in [
            "Never block the run waiting for usage or evidence.",
            "Make the app run in one command: `npm run dev`, then `run`.",
            "The second run failed under run/usage limits",
            "Add the line to `shift-log.md`.",
            "Read it as text: `[a](run/shift-log.md)`.",
            "[note]: run the tests again",
            "See https://example.com/runs/night/run/shift-log.md and npm run/usage.",
        ] {
            assert_eq!(night(prose), prose);
        }
    }

    #[test]
    fn a_path_in_prose_follows_its_file() {
        for (was, now) in [
            ("See run/shift-log.md.", "See runtime/shift-log.md."),
            ("in `run/usage`", "in `runtime/usage`"),
            ("in run/usage/", "in runtime/usage/"),
            ("the run/ folder", "the runtime/ folder"),
            (
                "at runs/night/run/shift-log.md",
                "at shifts/night/runtime/shift-log.md",
            ),
            (
                "at .nightshift/runs/night/punch-list.md",
                "at .nightshift/shifts/night/punch-list.md",
            ),
        ] {
            assert_eq!(night(was), now);
        }
    }

    #[test]
    fn every_form_of_link_follows_its_file() {
        for (was, now) in [
            ("[a](run/shift-log.md)", "[a](runtime/shift-log.md)"),
            ("[a](run/shift-log.md#top)", "[a](runtime/shift-log.md#top)"),
            (
                "[a](run/evidence/my%20log.txt)",
                "[a](runtime/evidence/my%20log.txt)",
            ),
            (
                "[a](<run/evidence/my log.txt>)",
                "[a](<runtime/evidence/my log.txt>)",
            ),
            (
                "[a](run/shift-log.md \"the (first) log\")",
                "[a](runtime/shift-log.md \"the (first) log\")",
            ),
            (
                "[a](<run/evidence/my log.txt> 'it :)')",
                "[a](<runtime/evidence/my log.txt> 'it :)')",
            ),
            (
                "<a class=\"x\" href=\"run/shift-log.md\">a</a>",
                "<a class=\"x\" href=\"runtime/shift-log.md\">a</a>",
            ),
            (
                "<img src='run/evidence/my%20log.txt'>",
                "<img src='runtime/evidence/my%20log.txt'>",
            ),
            (
                "[a]: <run/evidence/my log.txt> \"t\"",
                "[a]: <runtime/evidence/my log.txt> \"t\"",
            ),
            (
                "[a]: run/shift-log.md \"t\"",
                "[a]: runtime/shift-log.md \"t\"",
            ),
            (
                "a ` then [a](run/shift-log.md)",
                "a ` then [a](runtime/shift-log.md)",
            ),
            (
                "[keep](../../inbox/keep.md) [web](https://x.y/run/)",
                "[keep](../../inbox/keep.md) [web](https://x.y/run/)",
            ),
        ] {
            assert_eq!(night(was), now);
        }
    }

    #[test]
    fn a_link_keeps_its_target_when_another_file_takes_its_old_place() {
        // From its new folder `../b/x.md` would open another shift's file.
        let made = [
            ("old/a/one", "new/a"),
            ("old/b", "new/c"),
            ("other/b", "new/b"),
        ];
        let (out, _) = moved(
            "[b](../../b/x.md)\n",
            ("old/a/one", "new/a"),
            &made,
            &["old/a/one/f.md", "old/b/x.md", "other/b/x.md"],
        );
        assert_eq!(out, "[b](../c/x.md)\n");
    }

    #[test]
    fn fenced_text_stays_and_the_last_line_keeps_its_ending() {
        let text = "````\n```\n[a](run/shift-log.md)\n````\n[a](run/shift-log.md)";
        assert_eq!(
            night(text),
            "````\n```\n[a](run/shift-log.md)\n````\n[a](runtime/shift-log.md)"
        );
    }

    #[test]
    fn a_link_an_earlier_move_broke_is_carried() {
        let moves = vec![("receipts".to_owned(), "shifts/n/receipts".to_owned())];
        let exists = |p: &str| p == "shifts/n/receipts/a.md";
        let links = Links {
            was: &exists,
            exists: &exists,
            made: &[],
            moves: &moves,
            from: "shifts/n".into(),
            dir: "shifts/n".into(),
            olds: vec!["shifts/n".into(), String::new()],
            canon: false,
            textpaths: true,
            whole: NOWHERE,
        };
        let (out, changes) = links.run("[a](receipts/a.md) `x](y)`\nreceipts/a.md.\n");
        assert_eq!(out, "[a](receipts/a.md) `x](y)`\nreceipts/a.md.\n");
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
