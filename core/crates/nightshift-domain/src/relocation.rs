//! What the records of a project write of the folder they are in, written for the place that folder
//! has once it is renamed or moved: the fields of the runtime's own records, the paths a list
//! names, and the links of a Markdown page. A path that does not lead into the folder stays as it
//! is, and so does a link that opens the same way from the new place.

use std::cmp::Reverse;

use crate::archive::links;
use crate::layout::{
    LayoutTable, LAYOUT_VERSION, RECEIPTS_FOLDER, RUNTIME_FOLDER, STATE_FOLDER, WORKTREES_FOLDER,
};
use crate::migrate::{
    encoded, ends_before, parts, relative_path, resolve, slashed, spelled, split_frag,
    starts_after, written,
};
use crate::path_text::is_absolute;
use crate::sharing::covers;

/// How a link may open that names a file by its whole path.
const WHOLE_LINKS: [&str; 3] = ["", "file:///", "file://"];

/// The lists whose lines hold orders and paths to run or paste.
const LISTS: [&str; 10] = [
    "punch-list",
    "shift-items",
    "shift-gates",
    "plan-gates",
    "plan-list",
    "plan-items",
    "drafting-table",
    "work-orders",
    "opportunity-map",
    "product-research",
];

/// What a runtime folder holds that is no record of the runtime's own fields: what was seen, said
/// and counted, and copies.
const NO_FIELDS: [&str; 6] = [
    "events",
    "evidence",
    "computer-use",
    "helpers",
    "characters",
    "provision-baseline",
];

/// The extensions of the files a runtime folder holds that are no record of its own fields.
const NO_FIELD_EXTENSIONS: [&str; 6] = ["log", "jsonl", "json", "md", "tsv", "bak"];

/// The folder of a shift that holds evidence.
const EVIDENCE: &str = "evidence";

/// How a file of the records writes the places it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writes {
    /// In fields the runtime reads back.
    Fields,
    /// In orders and paths to paste, and in links.
    Orders,
    /// In the links of a page.
    Links,
    /// As it was then: a log, evidence, or a file of another kind.
    History,
}

impl Writes {
    /// How the state file `rel` writes them.
    #[must_use]
    pub fn of(table: &LayoutTable, rel: &str) -> Self {
        let mut folders: Vec<&str> = rel.split('/').collect();
        let name = folders.pop().unwrap_or_default();
        if folders.first() == Some(&WORKTREES_FOLDER) {
            return Self::History;
        }
        if let Some(at) = folders.iter().rposition(|f| *f == RUNTIME_FOLDER) {
            let below = folders.get(at + 1).copied().unwrap_or_default();
            let fields = !NO_FIELDS.contains(&below)
                && !below.starts_with("usage")
                && !NO_FIELD_EXTENSIONS.iter().any(|e| has_extension(name, e));
            return if fields { Self::Fields } else { Self::History };
        }
        let deep = folders
            .iter()
            .rposition(|f| *f == RECEIPTS_FOLDER)
            .is_some_and(|at| at + 1 < folders.len());
        if deep || folders.contains(&EVIDENCE) || !has_extension(name, "md") {
            return Self::History;
        }
        let list = LISTS
            .iter()
            .filter_map(|key| table.path_at(LAYOUT_VERSION, key))
            .any(|pattern| covers(pattern, rel));
        if list {
            Self::Orders
        } else {
            Self::Links
        }
    }
}

fn has_extension(name: &str, extension: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case(extension))
}

/// A records folder that has another place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relocation {
    /// Every way its earlier place is written whole, with `/` between folders; first the real one.
    was: Vec<String>,
    /// Its place now, written whole, with `/` between folders.
    now: String,
    /// Its earlier place and the one now as a message names them: from the project's folder, or
    /// whole for one outside it.
    named: (String, String),
}

/// The root a whole path starts with: `/`, or the `//` of a share; empty for one that starts with a
/// drive.
fn root(path: &str) -> &str {
    &path[..path.len() - path.trim_start_matches('/').len()]
}

/// The drive a Windows path starts with.
fn drive(path: &str) -> Option<&str> {
    path.split('/').next().filter(|first| first.ends_with(':'))
}

/// `path` with each of its names percent-encoded; a drive keeps its colon.
fn encoded_whole(path: &str) -> String {
    let drive = drive(path).unwrap_or_default();
    format!("{drive}{}", encoded(&path[drive.len()..]))
}

impl Relocation {
    /// The folder that was at `was`, however that is written, and is at `now`; `named` are the two
    /// as a message names them from the project.
    #[must_use]
    pub fn new(was: &[String], now: &str, named: (String, String)) -> Self {
        Self {
            was: was.iter().map(|path| slashed(path)).collect(),
            now: now.to_owned(),
            named,
        }
    }

    /// Where `path`, written whole, is now; `None` for one that was not in the folder.
    #[must_use]
    pub fn carried(&self, path: &str) -> Option<String> {
        let plain = slashed(path);
        let len = self.was.iter().find_map(|was| {
            let rest = plain.strip_prefix(was.as_str())?;
            (rest.is_empty() || rest.starts_with('/')).then_some(was.len())
        })?;
        Some(format!("{}{}", like(&path[..len], &self.now), &path[len..]))
    }

    /// `text`, a record of `name=value` lines, with each value that names a place in the folder, and
    /// each such cell of a value that holds several, written for where that place is now.
    #[must_use]
    pub fn fields(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            let body = line.trim_end_matches(['\n', '\r']);
            let (name, value) = match body.split_once('=') {
                Some((name, value)) if self.carried(body).is_none() => {
                    (&body[..=name.len()], value)
                }
                _ => ("", body),
            };
            let cells: Vec<String> = value
                .split('\t')
                .map(|cell| self.carried(cell).unwrap_or_else(|| cell.to_owned()))
                .collect();
            out.extend([name, &cells.join("\t"), &line[body.len()..]]);
        }
        out
    }

    /// `text`, a list people run and paste from, with each path into the folder written for where it
    /// is now, whether it is written whole or from the project's folder.
    #[must_use]
    pub fn orders(&self, text: &str) -> String {
        let plain = slashed(text);
        let mut found = self.whole_mentions(text, &plain);
        found.extend(self.short_mentions(&plain));
        // Of two that start at one place, the longer names it.
        found.sort_by_key(|m| (m.start, Reverse(m.end)));
        let (mut out, mut done) = (String::with_capacity(text.len()), 0);
        for mention in found {
            if mention.start < done {
                continue;
            }
            out.push_str(&text[done..mention.start]);
            out.push_str(&mention.now);
            done = mention.end;
        }
        out.push_str(&text[done..]);
        out
    }

    /// Whether `text`, settings a person wrote as JSON, names a place in the folder by a path that
    /// no longer leads there: whole, or from the project's folder by a name of its own. The default
    /// name means the folder in use, wherever that is.
    #[must_use]
    pub fn leaves_behind(&self, text: &str) -> bool {
        let text = text.replace("\\\\", "\\");
        let plain = slashed(&text);
        !self.whole_mentions(&text, &plain).is_empty()
            || self.named.0 != STATE_FOLDER && !self.short_mentions(&plain).is_empty()
    }

    /// Where `text`, which is `plain` with `/` between folders, names the folder whole.
    fn whole_mentions(&self, text: &str, plain: &str) -> Vec<Mention> {
        let mut found = Vec::new();
        for was in &self.was {
            for (start, _) in plain.match_indices(was.as_str()) {
                let end = start + was.len();
                let after = &plain[end..];
                if starts_after(&plain[..start]) && (after.starts_with('/') || ends_before(after)) {
                    found.push(Mention {
                        start,
                        end,
                        now: like(&text[start..end], &self.now),
                    });
                }
            }
        }
        found
    }

    /// Where `plain` names a place in the folder from the project's folder. A list written again
    /// already names the place now, and that is not taken for the earlier one it may end with.
    fn short_mentions(&self, plain: &str) -> Vec<Mention> {
        let (was, now) = &self.named;
        if is_absolute(was) {
            return Vec::new();
        }
        plain
            .match_indices(&format!("{was}/"))
            .filter_map(|(at, _)| {
                let end = at + was.len();
                let before = &plain[..at];
                let dotted = before.strip_suffix("./").filter(|b| starts_after(b));
                let done = now.ends_with(was.as_str()) && plain[..end].ends_with(now.as_str());
                if done || dotted.is_none() && !starts_after(before) {
                    return None;
                }
                let start = dotted.filter(|_| is_absolute(now)).map_or(at, str::len);
                Some(Mention {
                    start,
                    end,
                    now: now.clone(),
                })
            })
            .collect()
    }

    /// `text`, the Markdown page at `rel` in the folder, with each link that names the folder whole,
    /// or leads out of it to something `is_there`, written for the page's place now.
    #[must_use]
    pub fn page(&self, rel: &str, text: &str, is_there: &dyn Fn(&str) -> bool) -> String {
        let dir = rel.rsplit_once('/').map_or("", |(dir, _)| dir);
        let mut changed = false;
        let mut next = links(text, |target| {
            let now = self.link(dir, target, is_there);
            changed |= now.is_some();
            now.unwrap_or_else(|| target.to_owned())
        });
        if !changed {
            return text.to_owned();
        }
        if !text.ends_with('\n') {
            next.pop();
        }
        next
    }

    /// The link target `raw` of a page in the folder's `dir`, written for the page's place now;
    /// `None` when it stays as it is.
    fn link(&self, dir: &str, raw: &str, is_there: &dyn Fn(&str) -> bool) -> Option<String> {
        let (lead, target, tail) = parts(raw);
        let (path, frag) = split_frag(target);
        let read = spelled(path);
        let plain = read.as_deref().unwrap_or(path);
        let (opens, now) = if relative_path(plain) {
            ("", self.leaving(dir, plain, is_there)?)
        } else {
            WHOLE_LINKS
                .into_iter()
                .find_map(|opens| Some((opens, self.carried(plain.strip_prefix(opens)?)?)))?
        };
        let spaced = now.contains(char::is_whitespace) && !path.contains(' ');
        let now = if read.is_some() || spaced {
            encoded_whole(&now)
        } else {
            now
        };
        Some(format!("{lead}{opens}{now}{frag}{tail}"))
    }

    /// The relative link `path` of a page in the folder's `dir`, written for the page's place now;
    /// `None` when it stays in the folder, leads to nothing, or opens the same way from there.
    fn leaving(&self, dir: &str, path: &str, is_there: &dyn Fn(&str) -> bool) -> Option<String> {
        if resolve(dir, path).split('/').next() != Some("..") {
            return None;
        }
        let was = self.was.first()?;
        let there = resolve(&format!("{was}/{dir}"), path);
        if there.split('/').next() == Some("..") {
            return None;
        }
        let there = format!("{}{there}", root(was));
        let carried = self.carried(&there);
        let now = carried.as_deref().unwrap_or(&there);
        if !is_there(now) {
            return None;
        }
        let slash = if path.ends_with('/') { "/" } else { "" };
        let (here, to) = (resolve(&self.now, dir), resolve("", now));
        if drive(&here) != drive(&to) {
            return Some(format!("{now}{slash}"));
        }
        let way = written(&here, &to, slash);
        let same = carried.is_none() && way == written(&resolve(was, dir), &to, slash);
        (!same).then_some(way)
    }
}

/// A stretch of a text that names the folder, and what names it now.
struct Mention {
    start: usize,
    end: usize,
    now: String,
}

/// `path` with the separators the path `text` is written with.
fn like(text: &str, path: &str) -> String {
    if text.contains('\\') && !text.contains('/') {
        path.replace('/', "\\")
    } else {
        path.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn renamed() -> Relocation {
        Relocation::new(
            &["/w/my app/.nightshift".to_owned()],
            "/w/my app/.records",
            (".nightshift".to_owned(), ".records".to_owned()),
        )
    }

    fn moved_out() -> Relocation {
        Relocation::new(
            &["/w/app/.nightshift".to_owned()],
            "/data/kept/app",
            (".nightshift".to_owned(), "/data/kept/app".to_owned()),
        )
    }

    #[test]
    fn a_record_names_its_worktrees_where_they_are_and_keeps_every_other_field() {
        let record =
            "path=/w/my app/.nightshift/worktrees/n1\nbranch=night\ncheckout=/w/my app\naside=\n\
                      read=n\tapi\t/w/my app/.nightshift/worktrees/n1/api\tnight\tc\tt\r\n";
        assert_eq!(
            renamed().fields(record),
            "path=/w/my app/.records/worktrees/n1\nbranch=night\ncheckout=/w/my app\naside=\n\
             read=n\tapi\t/w/my app/.records/worktrees/n1/api\tnight\tc\tt\r\n"
        );
        let other = "path=/w/my app/.nightshift-2/x\nfolder=/w/my app/.nightshift";
        assert_eq!(
            renamed().fields(other),
            "path=/w/my app/.nightshift-2/x\nfolder=/w/my app/.records"
        );
    }

    #[test]
    fn a_record_that_is_one_path_with_an_equals_sign_in_it_is_carried() {
        let r = Relocation::new(
            &["/w/a=b/.nightshift".to_owned()],
            "/w/a=b/.records",
            (".nightshift".to_owned(), ".records".to_owned()),
        );
        assert_eq!(
            r.fields("/w/a=b/.nightshift/worktrees/n1\npath=/w/a=b/.nightshift/x\n"),
            "/w/a=b/.records/worktrees/n1\npath=/w/a=b/.records/x\n"
        );
    }

    #[test]
    fn a_windows_record_keeps_its_separators() {
        let r = Relocation::new(
            &[r"C:\w\app\.nightshift".to_owned()],
            "C:/w/app/.records",
            (".nightshift".to_owned(), ".records".to_owned()),
        );
        assert_eq!(
            r.fields("path=C:\\w\\app\\.nightshift\\worktrees\\n1\nto=C:/w/app/.nightshift/a\n"),
            "path=C:\\w\\app\\.records\\worktrees\\n1\nto=C:/w/app/.records/a\n"
        );
    }

    #[test]
    fn an_order_of_a_list_names_the_folder_where_it_is() {
        let order = "`touch \"/w/my app/.nightshift/shifts/n/STOP\"` or \"/w/my app/.nightshift/shifts/n\\STOP\", \
                     `./.nightshift/rules.json`, .nightshift/plans/a.md.";
        assert_eq!(
            renamed().orders(order),
            "`touch \"/w/my app/.records/shifts/n/STOP\"` or \"/w/my app/.records/shifts/n\\STOP\", \
             `./.records/rules.json`, .records/plans/a.md."
        );
        assert_eq!(
            moved_out().orders("read `./.nightshift/rules.json` and .nightshift/plans/a.md"),
            "read `/data/kept/app/rules.json` and /data/kept/app/plans/a.md"
        );
        let others =
            "/other/.nightshift/shifts/n/STOP https://x.y/.nightshift/a /w/my app/.nightshift-2/a";
        assert_eq!(renamed().orders(others), others);
    }

    #[test]
    fn a_list_written_again_twice_reads_as_written_once() {
        let r = Relocation::new(
            &["/w/app/records".to_owned()],
            "/w/app/old records",
            ("records".to_owned(), "old records".to_owned()),
        );
        let once = r.orders("see records/rules.json and /w/app/records/plans/a.md");
        assert_eq!(
            once,
            "see old records/rules.json and /w/app/old records/plans/a.md"
        );
        assert_eq!(r.orders(&once), once);
    }

    #[test]
    fn settings_that_no_longer_lead_into_the_folder_are_told_from_those_that_do() {
        let own_name = Relocation::new(
            &[r"C:\w\app\records".to_owned()],
            "C:/w/app/kept",
            ("records".to_owned(), "kept".to_owned()),
        );
        for (place, text, stale) in [
            (renamed(), r#"{"a": "/w/my app/.nightshift/x.md"}"#, true),
            (renamed(), r#"{"a": ".nightshift/x.md"}"#, false),
            (own_name.clone(), r#"{"a": "records/x.md"}"#, true),
            (
                own_name.clone(),
                r#"{"a": "C:\\w\\app\\records\\x.md"}"#,
                true,
            ),
            (own_name, r#"{"a": "my-records/x"}"#, false),
        ] {
            assert_eq!(place.leaves_behind(text), stale, "{text}");
        }
    }

    #[test]
    fn a_link_out_of_the_folder_opens_from_its_new_place() {
        let there = |path: &str| path == "/w/app/src/a b.rs" || path == "/w/app/src";
        let page =
            "[a](../../../src/a%20b.rs#L3) [src](../../../src/) [own](../../shifts/n/README.md) \
                    [gone](../../../src/gone.rs) `[code](../../../src/)`\n";
        assert_eq!(
            moved_out().page("plans/x/plan.md", page, &there),
            "[a](../../../../../w/app/src/a%20b.rs#L3) [src](../../../../../w/app/src/) [own](../../shifts/n/README.md) \
             [gone](../../../src/gone.rs) `[code](../../../src/)`\n"
        );
    }

    #[test]
    fn a_link_between_two_folders_of_one_parent_stays_as_written() {
        let page = "[a](./../src/a.rs) and [b](https://x.y/z)";
        assert_eq!(renamed().page("notes.md", page, &|_| true), page);
    }

    #[test]
    fn a_link_written_whole_or_by_the_folders_name_leads_into_the_new_place() {
        let there = |path: &str| path == "/data/kept/app/rules.json";
        assert_eq!(
            moved_out().page(
                "plans/x/plan.md",
                "[a](/w/app/.nightshift/archive/n/README.md) [b](file:///w/app/.nightshift/rules.json) \
                 [c](<../../../.nightshift/rules.json> \"rules\")",
                &there,
            ),
            "[a](/data/kept/app/archive/n/README.md) [b](file:///data/kept/app/rules.json) \
             [c](<../../rules.json> \"rules\")"
        );
        assert_eq!(
            renamed().page("notes.md", "[a](../.nightshift/rules.json)\n", &|_| true),
            "[a](rules.json)\n"
        );
    }

    #[test]
    fn each_file_is_written_again_only_as_far_as_something_reads_it() {
        let table = LayoutTable::parse(
            "punch-list\t4\tshifts/*/punch-list.md\tfile\nplan-list\t4\tplans/*/punch-list.md\tfile\n\
             drafting-table\t2\tstaging/drafting-table.md\tfile\n",
        )
        .expect("a table");
        for (rel, writes) in [
            ("shifts/n/runtime/agent", Writes::Fields),
            ("archive/n/agents/builder-1/runtime/reading", Writes::Fields),
            ("shifts/n/runtime/.pending-filing", Writes::Fields),
            ("runtime/work-target", Writes::Fields),
            (
                "shifts/n/runtime/repository-worktrees/my.app",
                Writes::Fields,
            ),
            ("shifts/n/runtime/watchman.log", Writes::History),
            ("shifts/n/runtime/evidence/ab/log.md", Writes::History),
            ("shifts/n/runtime/usage-ab/note", Writes::History),
            ("shifts/n/punch-list.md", Writes::Orders),
            ("staging/drafting-table.md", Writes::Orders),
            ("archive/n/punch-list.md", Writes::Links),
            ("shifts/n/receipts/01-a.md", Writes::Links),
            ("shifts/n/receipts/01-a/notes.md", Writes::History),
            ("archive/n/evidence/a.md", Writes::History),
            ("worktrees/n1/readme.md", Writes::History),
            ("rules.json", Writes::History),
        ] {
            assert_eq!(Writes::of(&table, rel), writes, "{rel}");
        }
    }
}
