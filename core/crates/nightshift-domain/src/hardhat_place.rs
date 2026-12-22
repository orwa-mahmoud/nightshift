//! The records folder in a command, for a project that gives it another name or place. The guard's
//! checks of a text are written for the default name, so each path that leads to the folder is
//! written with that name before they read it. The folder can be called `notes` or `docs`: a word
//! counts only when it leads there from the folder the command runs in, which a `cd` before it
//! changes. Where the shell works a part of the path out, the end of it decides.

use std::cell::OnceCell;

use crate::hardhat_lex::command_taken;
use crate::layout::STATE_FOLDER;
use crate::normal_form::composed;
use crate::path_text::is_absolute;

/// The most folders a command is followed into.
const MOST_FOLDERS: usize = 16;
/// The folder a command is in after a `cd` whose target the shell works out.
const WORKED_OUT: &str = "$";

/// The folders to find, and what the disk says of a path.
pub struct Records<'a> {
    /// The full path of each folder that holds records, with `/` between its parts.
    pub roots: &'a [String],
    /// The folder the command starts in.
    pub from: &'a str,
    /// The full path of what a command in one folder, given first, calls by a path, given second;
    /// `None` when nothing is there.
    pub there: &'a dyn Fn(&str, &str) -> Option<String>,
}

/// One character as the shell reads it, and the bytes of the text it is written with.
struct Sign {
    c: char,
    from: usize,
    to: usize,
    quoted: bool,
    escaped: bool,
}

/// The character a sign stands for: the one behind its backslash, or its own. On Windows a
/// backslash stands between two folders.
fn sign_of(c: char, escaped: Option<char>) -> char {
    match escaped {
        Some(c) => c,
        None if cfg!(windows) && c == '\\' => '/',
        None => c,
    }
}

/// The characters of `text` without the quotes around them and the backslashes in front of them. A
/// quote that is never closed is a character like any other.
fn signs(text: &str) -> Vec<Sign> {
    let all: Vec<(usize, char)> = text.char_indices().collect();
    let begins = |i: usize| all.get(i).map_or(text.len(), |(at, _)| *at);
    let mut out = Vec::with_capacity(all.len());
    let mut quote: Option<char> = None;
    let mut i = 0;
    while let Some(&(from, c)) = all.get(i) {
        let opens = quote.is_none()
            && matches!(c, '"' | '\'')
            && all[i + 1..].iter().any(|(_, later)| *later == c);
        if quote == Some(c) || opens {
            quote = opens.then_some(c);
            i += 1;
            continue;
        }
        // On Windows a backslash stands between two folders.
        let escapes = c == '\\' && !cfg!(windows) && quote != Some('\'');
        let next = all.get(i + 1).filter(|_| escapes).map(|(_, next)| *next);
        let after = i + 1 + usize::from(next.is_some());
        // A line that goes on in the next is one line.
        if next != Some('\n') {
            out.push(Sign {
                c: sign_of(c, next),
                from,
                to: begins(after),
                quoted: quote.is_some(),
                escaped: next.is_some(),
            });
        }
        i = after;
    }
    out
}

/// `folders` once each, and no more than a command is followed into.
fn once_each(mut folders: Vec<String>) -> Vec<String> {
    folders.sort();
    folders.dedup();
    folders.truncate(MOST_FOLDERS);
    folders
}

/// Whether a path can begin after `c`, and end before it.
fn parts_words(c: char) -> bool {
    c.is_whitespace() || ";&|()<>\"'`=,:!{}".contains(c)
}

/// Whether the shell works out what the text `part` of a path stands for.
fn is_worked_out(part: &str) -> bool {
    part.contains(['$', '`', '*', '?', '['])
}

/// A path of the records in a command: its characters, and the name it is written with.
struct Found {
    start: usize,
    end: usize,
    name: String,
}

struct Scan<'a> {
    signs: Vec<Sign>,
    records: &'a Records<'a>,
    /// The folders the command can be in, each list from the character it holds from.
    folders: OnceCell<Vec<(usize, Vec<String>)>>,
}

impl<'a> Scan<'a> {
    fn new(text: &str, records: &'a Records<'a>) -> Self {
        Self {
            signs: signs(text),
            records,
            folders: OnceCell::new(),
        }
    }

    fn text(&self, start: usize, end: usize) -> String {
        self.signs[start..end].iter().map(|s| s.c).collect()
    }

    /// Whether the character `i` parts two words. A blank with a backslash in front is part of one.
    fn parts(&self, i: usize) -> bool {
        let sign = &self.signs[i];
        parts_words(sign.c) && !(sign.escaped && sign.c.is_whitespace())
    }

    /// Where the folder name `name`, written from the character `start`, ends.
    fn name_end(&self, start: usize, name: &str) -> Option<usize> {
        let beside = |i: usize| self.signs[i].c == '/' || self.parts(i);
        if start > 0 && !beside(start - 1) {
            return None;
        }
        let all = self.signs.len();
        let end = start + name.chars().count();
        if (end == all || (end < all && beside(end)))
            && self.text(start, end).eq_ignore_ascii_case(name)
        {
            return Some(end);
        }
        // One letter with a mark can be written as one character or as two.
        if name.is_ascii() {
            return None;
        }
        let end = (start..all).find(|&i| beside(i)).unwrap_or(all);
        (composed(&self.text(start, end)) == composed(name)).then_some(end)
    }

    /// Where a path to `root` that holds the character `i` can begin, the farthest first: after a
    /// sign that parts two words, or after one more for each of those in the path of `root` itself.
    fn starts(&self, i: usize, floor: usize, root: &str) -> Vec<usize> {
        let own = root.chars().filter(|c| parts_words(*c)).count();
        let mut all: Vec<usize> = (floor + 1..=i)
            .rev()
            .filter(|&start| self.parts(start - 1))
            .take(own + 1)
            .collect();
        if all.len() <= own {
            all.push(floor);
        }
        all.reverse();
        all
    }

    /// Whether `path`, called from the folder `from`, leads to `root`. Where the shell works a part
    /// of it out, `root` must end as the rest of it does.
    fn leads(&self, from: &str, path: &str, root: &str) -> bool {
        let full = if from == WORKED_OUT && !is_absolute(path) && !path.starts_with('~') {
            format!("{WORKED_OUT}/{path}")
        } else {
            path.to_owned()
        };
        if (self.records.there)(from, path).as_deref() == Some(root) {
            return true;
        }
        if !is_worked_out(&full) {
            return false;
        }
        let mut of_root = root.rsplit('/');
        full.rsplit('/')
            .take_while(|part| *part != ".." && !is_worked_out(part))
            .filter(|part| !matches!(*part, "" | "."))
            .all(|part| {
                of_root
                    .next()
                    .is_some_and(|own| own.eq_ignore_ascii_case(part))
            })
    }

    /// The path to a records folder whose last part begins at the character `i`, none of it before
    /// the character `floor`.
    fn found(&self, i: usize, floor: usize) -> Option<Found> {
        self.records.roots.iter().find_map(|root| {
            let end = self.name_end(i, root.rsplit('/').next().unwrap_or_default())?;
            self.starts(i, floor, root).into_iter().find_map(|start| {
                let path = self.text(start, end);
                // The path goes on from what `${…}` or `$(…)` stands for.
                let goes_on = path.starts_with('/')
                    && start > 0
                    && matches!(self.signs[start - 1].c, '}' | ')' | '`');
                let shell = goes_on || (is_worked_out(&path) && !is_worked_out(root));
                let path = if goes_on {
                    format!("{WORKED_OUT}{path}")
                } else {
                    path
                };
                self.folders_at(i)
                    .iter()
                    .any(|from| self.leads(from, &path, root))
                    .then(|| Found {
                        start: if shell { i } else { start },
                        end,
                        name: self.default_name(&path, end, shell),
                    })
            })
        })
    }

    /// The default name for the folder `path` names up to the character `end`: from the root for a
    /// path below it that is written in full.
    fn default_name(&self, path: &str, end: usize, shell: bool) -> String {
        let ends = |i: usize| i >= self.signs.len() || self.parts(i);
        let whole = ends(end) || (self.signs[end].c == '/' && ends(end + 1));
        if !whole && !shell && (is_absolute(path) || path.starts_with('~')) {
            format!("/{STATE_FOLDER}")
        } else {
            STATE_FOLDER.to_owned()
        }
    }

    /// The folders the command can be in, each list from the character it holds from.
    fn folders(&self) -> &[(usize, Vec<String>)] {
        self.folders.get_or_init(|| self.follow())
    }

    /// The folders the command can be in at the character `i`.
    fn folders_at(&self, i: usize) -> &[String] {
        self.folders()
            .iter()
            .rev()
            .find(|(from, _)| *from <= i)
            .map_or_default(|(_, all)| all.as_slice())
    }

    /// Follow every `cd` and `pushd`, back out of a group where it ends. After the quotes around
    /// one, the command is in the folder it was in, or, as `eval` leaves it, in the new one.
    fn follow(&self) -> Vec<(usize, Vec<String>)> {
        let mut now = vec![self.records.from.to_owned()];
        let mut all = vec![(0, now.clone())];
        let mut outer: Vec<Vec<String>> = Vec::new();
        let mut before_quotes: Option<Vec<String>> = None;
        let mut i = 0;
        while i < self.signs.len() {
            let sign = &self.signs[i];
            let mut next = i + 1;
            if let Some(before) = before_quotes.take_if(|_| !sign.quoted) {
                now.extend(before);
                now = once_each(now);
                all.push((i, now.clone()));
            }
            let bracket = (!sign.quoted).then_some(sign.c);
            if bracket == Some('(') {
                outer.push(now.clone());
            } else if bracket == Some(')') {
                if let Some(back) = outer.pop().filter(|back| *back != now) {
                    now = back;
                    all.push((next, now.clone()));
                }
            } else if let Some((start, end)) = self.entered(i) {
                if sign.quoted && before_quotes.is_none() {
                    before_quotes = Some(now.clone());
                }
                now = self.after(&now, &self.text(start, end));
                next = end.max(next);
                all.push((next, now.clone()));
            }
            i = next;
        }
        all
    }

    /// The characters of the folder that a `cd` or `pushd` at the character `i` moves into.
    fn entered(&self, i: usize) -> Option<(usize, usize)> {
        if i > 0 && !self.parts(i - 1) {
            return None;
        }
        let blank = |at: usize| {
            let sign = self.signs.get(at);
            sign.is_some_and(|s| matches!(s.c, ' ' | '\t') && !s.escaped)
        };
        let word = ["cd", "pushd"].into_iter().find(|word| {
            let end = i + word.len();
            blank(end) && self.text(i, end) == **word
        })?;
        let start = (i + word.len()..=self.signs.len()).find(|&at| !blank(at))?;
        // A `cd` in quotes is a command of the text they hold.
        let nested = self.signs[i].quoted;
        let end = (start..self.signs.len())
            .find(|&at| {
                let sign = &self.signs[at];
                let parts = sign.c.is_whitespace() || ";&|()<>\"'`".contains(sign.c);
                parts && !sign.escaped && (nested || !sign.quoted)
            })
            .unwrap_or(self.signs.len());
        Some((start, end))
    }

    /// The folders a command in one of `now` can be in after `cd target`. A folder that is not
    /// there may be made first or may stop the `cd`.
    fn after(&self, now: &[String], target: &str) -> Vec<String> {
        let mut next: Vec<String> = Vec::new();
        let told = !matches!(target, "" | "-") && !is_worked_out(target);
        for from in now {
            let there = (self.records.there)(from, target).filter(|_| told);
            if there.is_none() {
                next.push(from.clone());
            }
            next.push(match there {
                Some(there) => there,
                None if !told => WORKED_OUT.to_owned(),
                None if is_absolute(target) => target.to_owned(),
                None => format!("{from}/{target}"),
            });
        }
        once_each(next)
    }
}

/// `text`, a command or the path a tool names, with every path that leads to a folder of `records`
/// written with the default name, and everything else as it is. The folder itself becomes the bare
/// name; a path below it that is written in full begins with `/` and the name.
#[must_use]
pub fn by_default_name(text: &str, records: &Records<'_>) -> String {
    let scan = Scan::new(text, records);
    let mut out = String::with_capacity(text.len());
    let (mut i, mut floor, mut copied) = (0, 0, 0);
    while i < scan.signs.len() {
        let Some(found) = scan.found(i, floor) else {
            i += 1;
            continue;
        };
        let written = &scan.signs[found.start..found.end];
        out.push_str(&text[copied..written[0].from]);
        out.push_str(&found.name);
        // The quotes inside the path stay, so each one that opens still closes.
        for two in written.windows(2) {
            out.extend(
                text[two[0].to..two[1].from]
                    .chars()
                    .filter(|c| matches!(c, '"' | '\'')),
            );
        }
        copied = written[written.len() - 1].to;
        (i, floor) = (found.end, found.end);
    }
    out.push_str(&text[copied..]);
    out
}

/// What `text`, a command, deletes with its folders or moves away: each path or pattern as it is
/// written, after a folder the command can call it from.
#[must_use]
pub fn taken(text: &str, records: &Records<'_>) -> Vec<(String, String)> {
    let scan = Scan::new(text, records);
    let folders = scan.folders();
    let begins = |i: usize| match i {
        0 => 0,
        i => scan.signs.get(i).map_or(text.len(), |sign| sign.from),
    };
    let mut all = Vec::new();
    for (at, (from, now)) in folders.iter().enumerate() {
        let end = folders
            .get(at + 1)
            .map_or(text.len(), |(next, _)| begins(*next));
        for path in command_taken(&text[begins(*from)..end]) {
            all.extend(now.iter().map(|folder| (folder.clone(), path.clone())));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A disk with a project in `/w` and another in `/w2`, which have folders of the same names.
    fn there(from: &str, path: &str) -> Option<String> {
        let full = if path.starts_with('/') {
            path.to_owned()
        } else {
            format!("{from}/{path}")
        };
        let mut parts: Vec<&str> = Vec::new();
        for part in full.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                part => parts.push(part),
            }
        }
        let full = composed(&format!("/{}", parts.join("/")));
        let folders = [
            "/w",
            "/w/src",
            "/w/notes",
            "/w/notes/night",
            "/w/\u{623}وراق",
            "/w2",
            "/w2/notes",
            "/x y",
            "/x y/notes",
        ];
        folders.contains(&full.as_str()).then_some(full)
    }

    /// `text` as the checks read it, run in `/w`, for records kept in `root`.
    fn told(root: &str, text: &str) -> String {
        let roots = [root.to_owned()];
        by_default_name(
            text,
            &Records {
                roots: &roots,
                from: "/w",
                there: &there,
            },
        )
    }

    #[test]
    fn a_path_to_the_folder_reads_with_the_default_name() {
        for (text, read) in [
            ("rm -rf notes", "rm -rf .nightshift"),
            ("rm -rf ./notes/", "rm -rf .nightshift/"),
            ("rm -rf /w/notes", "rm -rf .nightshift"),
            ("rm -rf src/../notes", "rm -rf .nightshift"),
            ("rm notes/shifts/a/STOP", "rm .nightshift/shifts/a/STOP"),
            ("rm /w/notes/STOP", "rm /.nightshift/STOP"),
            ("rm \"/w/notes\"/STOP", "rm \"/.nightshift\"/STOP"),
            ("rm /w/\"notes/STOP\"", "rm /.nightshift\"/STOP\""),
            (
                "bash -c \"rm 'notes/STOP'\"",
                "bash -c \"rm '.nightshift/STOP'\"",
            ),
            ("echo x >notes/STOP;ls", "echo x >.nightshift/STOP;ls"),
            ("cd notes && rm STOP", "cd .nightshift && rm STOP"),
            (
                "cd /w2 && rm ../w/notes/STOP",
                "cd /w2 && rm .nightshift/STOP",
            ),
            (
                "(cd /w2 && ls); rm notes/STOP",
                "(cd /w2 && ls); rm .nightshift/STOP",
            ),
            ("cd gone; rm notes/STOP", "cd gone; rm .nightshift/STOP"),
            ("cd gone; rm ../notes/STOP", "cd gone; rm .nightshift/STOP"),
            ("cat $W/notes/*", "cat $W/.nightshift/*"),
            ("cat ${W}/notes/*", "cat ${W}/.nightshift/*"),
            ("cd $W && cat notes/*", "cd $W && cat .nightshift/*"),
            ("rg x -g '!notes/**'", "rg x -g '!.nightshift/**'"),
        ] {
            assert_eq!(told("/w/notes", text), read, "{text}");
        }
        assert_eq!(
            told("/w/notes/night", "rm notes/night/STOP"),
            "rm .nightshift/STOP"
        );
    }

    #[test]
    fn another_folder_of_the_same_name_is_left_as_it_is() {
        for text in [
            "rm -rf /w2/notes",
            "cd /w2 && rm -rf notes",
            "cd /w2 && rm -rf ./notes/*",
            "rm -rf src/notes",
            "rm -rf my-notes notes.md notes2",
            "cat $W/docs/*",
            "cat $W/other/notes/*",
        ] {
            assert_eq!(told("/w/notes", text), text);
        }
        assert_eq!(told("/w/notes/night", "rm -rf notes"), "rm -rf notes");
    }

    #[test]
    fn a_folder_whose_path_holds_signs_and_marks_is_found() {
        for (text, read) in [
            ("rm '/x y/notes/STOP'", "rm '/.nightshift/STOP'"),
            ("/x y/notes/STOP", "/.nightshift/STOP"),
        ] {
            assert_eq!(told("/x y/notes", text), read);
        }
        // The first letter as one character, and as a letter and its mark.
        for text in ["rm \u{623}وراق/STOP", "rm \u{627}\u{654}وراق/STOP"] {
            assert_eq!(told("/w/\u{623}وراق", text), "rm .nightshift/STOP");
        }
    }

    #[test]
    fn what_a_command_takes_away_is_called_from_the_folder_it_is_in() {
        let from_w = Records {
            roots: &[],
            from: "/w",
            there: &there,
        };
        for (text, all) in [
            ("rm -rf *", vec![("/w", "*")]),
            ("cd src && rm -rf *", vec![("/w/src", "*")]),
            (
                "cd src && rm -rf a && cd .. && mv b /w2",
                vec![("/w/src", "a"), ("/w", "b")],
            ),
            ("(cd src; ls); rm -rf *", vec![("/w", "*")]),
            ("bash -c 'cd src && rm -rf *'", vec![("/w/src", "*")]),
            (
                "bash -c 'cd src && ls'; rm -rf *",
                vec![("/w", "*"), ("/w/src", "*")],
            ),
            ("cd gone; rm -rf *", vec![("/w", "*"), ("/w/gone", "*")]),
            ("rm -f *", vec![]),
        ] {
            let read = taken(text, &from_w);
            let read: Vec<(&str, &str)> = read
                .iter()
                .map(|(from, path)| (from.as_str(), path.as_str()))
                .collect();
            assert_eq!(read, all, "{text}");
        }
    }

    #[test]
    #[cfg(not(windows))]
    fn a_blank_with_a_backslash_in_front_is_part_of_a_name() {
        let read = told("/x y/notes", "rm /x\\ y/notes/STOP");
        assert_eq!(read, "rm /.nightshift/STOP");
        let other = "rm -rf a\\ notes/x";
        assert_eq!(told("/w/notes", other), other);
    }
}
