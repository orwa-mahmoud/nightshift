//! The Git ignore file of the state folder, through a migration: while the moves are made it keeps
//! every record out of Git, and once they are made each record that was private still is.

use crate::system::fs;
use std::collections::{BTreeMap, BTreeSet};

use nightshift_domain::layout::{
    AGENTS_FOLDER, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER, LAYOUT_3_SHIFTS_FOLDER,
    LAYOUT_VERSION, RUNTIME_FOLDER, SHIFTS_FOLDER,
};
use nightshift_domain::list_files::{CONTRACT_FILE, ITEMS_FOLDER, ONE_FILE_LIST};
use nightshift_domain::migrate::{carried, Record};
use nightshift_domain::own_parts::GATES_FILE;
use nightshift_domain::sharing::{literal, BEGIN, END};

use super::moves::Moves;
use super::steps::Step;
use super::{entry, glob_match, Plan};
use crate::project::state_dir::is_plain_file;
use crate::record::sharing::{self, Repo};

/// The lines that keep every record out of Git while an apply is under way.
const HOLD: [&str; 3] = [
    "# nightshift migration — nothing here is shared until it finishes",
    "*",
    "# nightshift migration — end",
];
/// The line that says the ones before it already name each record's place in layout 4, and why
/// they name the earlier places too.
const CARRIED: &str = "# nightshift layout 4: lines for earlier places stay, for the private files of a clone that has not migrated";
/// How Nightshift's sharing block records a choice made for one path.
const CHOICE: &str = "# choice ";

/// An ignore line written for the place its records move to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Swap {
    pub(super) old: String,
    pub(super) new: String,
    /// Whether records stay at the old place, in this clone or another, so the old line stays.
    pub(super) keep: bool,
}

impl Swap {
    /// The record of this swap in the ignore file `file`.
    fn record(&self, file: &str) -> Record {
        if self.keep {
            Record::Ignore(file.to_owned(), self.new.clone())
        } else {
            Record::Line(file.to_owned(), self.old.clone(), self.new.clone())
        }
    }
}

/// Whether `text` holds every record out of Git for an apply under way.
pub(super) fn held(text: &str) -> bool {
    text.lines().any(|l| l == HOLD[0])
}

/// `text` with the lines that hold every record out of Git at its end, where they win.
pub(super) fn holding(text: &str) -> String {
    let gap = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    format!("{text}{gap}{}\n", HOLD.join("\n"))
}

/// `text` without the lines [`holding`] adds.
pub(super) fn released(text: &str) -> String {
    let mut inside = false;
    text.split_inclusive('\n')
        .filter(|l| {
            let line = l.trim_end();
            inside |= line == HOLD[0];
            let kept = !inside;
            inside &= line != HOLD[2];
            kept
        })
        .collect()
}

/// Add `line` to `out` with its own line end, or a plain one when it has none.
fn push_line(out: &mut String, line: &str, ending: &str) {
    out.push_str(line);
    out.push_str(if ending.is_empty() { "\n" } else { ending });
}

/// Add each of `lines` to `out`, all with the same line end.
fn push_lines<'a>(out: &mut String, lines: impl IntoIterator<Item = &'a str>, ending: &str) {
    for line in lines {
        push_line(out, line, ending);
    }
}

/// `text` with each swap's old line written as its new one, or followed by it when the old one
/// stays, and each line of `add` it does not hold at its end. Nightshift's sharing block is written
/// anew with each choice, so an old line that stays leaves it and stands after it. Made twice, it
/// is made once.
pub(super) fn swapped(text: &str, swaps: &[Swap], add: &[String]) -> String {
    let have: BTreeSet<&str> = text.lines().collect();
    let mut out = String::new();
    let (mut block, mut left) = (false, Vec::new());
    for whole in text.split_inclusive('\n') {
        let line = whole.trim_end_matches('\n').trim_end_matches('\r');
        let ending = &whole[line.len()..];
        block |= line == BEGIN;
        let of_line: Vec<&Swap> = swaps.iter().filter(|s| s.old == line).collect();
        let stays = of_line.iter().any(|s| s.new == s.old);
        let goes = !stays && of_line.iter().any(|s| !s.keep);
        let news: Vec<&str> = of_line
            .iter()
            .map(|s| s.new.as_str())
            .filter(|new| goes || !have.contains(new))
            .collect();
        if block && !goes && !stays && !news.is_empty() {
            left.push(line);
        } else if !goes {
            push_line(&mut out, line, ending);
        }
        push_lines(&mut out, news, ending);
        if line == END {
            block = false;
            push_lines(&mut out, std::mem::take(&mut left), ending);
        }
    }
    push_lines(&mut out, left, "");
    let missing = add.iter().map(String::as_str);
    push_lines(&mut out, missing.filter(|l| !have.contains(l)), "");
    if add.is_empty() && !text.ends_with('\n') && swaps.iter().all(|s| !s.keep) {
        out.truncate(out.len().saturating_sub(1));
    }
    out
}

/// The state folder's files before the moves and where each ends.
struct Placed<'a> {
    repo: Repo,
    map: &'a Moves,
    files: Vec<String>,
    /// Each file the migration adds, after the record it is made from.
    new: &'a [(String, String)],
    /// Every file and folder once the moves are made.
    after: BTreeSet<String>,
}

impl Plan<'_> {
    /// The ignore file once the moves of `map` are made, as a step and the records that name its
    /// changes: each line that names an earlier place written for the current one, the old line
    /// kept while records stay at its place, the lines a shared project's plans need, and a line
    /// for every private file no other line would keep private. Each file of `new` is as private as
    /// the record before it, which it is made from.
    ///
    /// # Errors
    /// Git, which says what is private, cannot answer.
    pub(super) fn ignores(
        &self,
        map: &Moves,
        new: &[(String, String)],
        out: &mut Vec<Record>,
    ) -> Result<Option<Step>, String> {
        let Some(file) = self.cur("gitignore") else {
            return Ok(None);
        };
        let path = self.abs(&file);
        if entry(&path) && !is_plain_file(&path) {
            out.push(Record::Note(format!(
                "{file} stays as it is: it is not a plain file, and Nightshift writes no ignore file through a link"
            )));
            return Ok(None);
        }
        let text = released(&fs::read_to_string(&path).unwrap_or_default());
        let placed = self.placed_files(map, new)?;
        let kept =
            !(map.is_empty() && new.is_empty()) && read_by_clones(&placed.repo, &file, &text);
        let swaps = self.swaps(&text, (map, &placed.after), kept);
        let mut add = Vec::new();
        if entry(&path) {
            let was: Vec<&str> = text.lines().collect();
            let now = swapped(&text, &swaps, &[]);
            let now: Vec<String> = now.lines().map(str::to_owned).collect();
            add.extend(self.shared_plan_lines(&was, &now));
            add.extend(self.runtime_line(&now));
        }
        let is_of_a_list = |s: &Swap| list_lines(&s.old).is_some() || gates_line(&s.old).is_some();
        if kept && swaps.iter().any(|s| s.keep && !is_of_a_list(s)) {
            add.push(CARRIED.to_owned());
        }
        let changes = !(map.is_empty() && new.is_empty());
        let shown = if changes && self.git_reads(&placed.repo) {
            exposed(&placed, &text, &swapped(&text, &swaps, &add))
        } else {
            Ok(Vec::new())
        };
        match shown {
            Ok(lines) => add.extend(lines),
            Err(why) if !placed.repo.online => out.push(Record::Note(format!(
                "Git could not check which records {file} keeps private, so only the lines that name a moved folder changed: {why}"
            ))),
            Err(why) => return Err(why),
        }
        out.extend(
            swaps
                .iter()
                .filter(|s| s.new != s.old)
                .map(|s| s.record(&file)),
        );
        out.extend(add.iter().map(|l| Record::Ignore(file.clone(), l.clone())));
        Ok((!swaps.is_empty() || !add.is_empty()).then_some(Step::Ignore { file, swaps, add }))
    }

    /// The ignore file that holds every record out of Git while an apply runs; `None` when no Git
    /// repository could see one.
    pub(super) fn hold(&self) -> Option<String> {
        let file = self.cur("gitignore")?;
        let path = self.abs(&file);
        let plain = is_plain_file(&path) || !entry(&path);
        (plain && self.git_reads(&self.repo())).then_some(file)
    }

    /// Whether the ignore file still holds every record out of Git for an apply that stopped.
    pub(super) fn held(&self) -> Option<String> {
        self.cur("gitignore").filter(|f| {
            is_plain_file(&self.abs(f))
                && fs::read_to_string(self.abs(f)).is_ok_and(|text| held(&text))
        })
    }

    /// Whether Git shares the archive under the project's own rules, an unfinished apply's hold
    /// aside.
    ///
    /// # Errors
    /// Git cannot answer.
    pub(super) fn shares_archive(&self) -> Result<bool, String> {
        if self.held().is_none() {
            return Ok(crate::filing::archive::site_shares(self.site, "summaries"));
        }
        self.shares(&[format!("{}/shift/punch-list.md", self.archive_root())])
    }

    /// Whether Git shares any of `paths` under the state folder's own ignore file, an unfinished
    /// apply's hold aside.
    ///
    /// # Errors
    /// Git cannot answer.
    pub(super) fn shares(&self, paths: &[String]) -> Result<bool, String> {
        let repo = self.repo();
        if !repo.online || paths.is_empty() {
            return Ok(false);
        }
        let file = self.ns.join(sharing::IGNORE_FILE);
        let text = if is_plain_file(&file) {
            fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?
        } else {
            String::new()
        };
        let own = released(&text);
        if !repo.shared_under(!own.is_empty()) {
            return Ok(false);
        }
        let probes: Vec<String> = paths.iter().map(|p| repo.from_top(p)).collect();
        let ignored = sharing::ignored_with(&repo, &own, &probes, &[])?;
        Ok(probes.iter().any(|p| !ignored.contains(p)))
    }

    /// The repository that sees the records; none does beside a private backup, which the project's
    /// cannot look into.
    pub(super) fn repo(&self) -> Repo {
        let mut repo = Repo::of(self.site.workspace());
        repo.online &= !repo.backup;
        repo
    }

    /// Whether a Git repository reads the state folder's ignore rules, or would.
    fn git_reads(&self, repo: &Repo) -> bool {
        repo.online || repo.backup || entry(&self.ns.join(sharing::IGNORE_FILE))
    }

    fn placed_files<'m>(
        &self,
        map: &'m Moves,
        new: &'m [(String, String)],
    ) -> Result<Placed<'m>, String> {
        let tree = sharing::tree(&self.ns)?;
        let after = tree
            .files
            .iter()
            .chain(&tree.dirs)
            .map(|p| carried(map, p))
            .collect();
        Ok(Placed {
            repo: self.repo(),
            map,
            files: tree.files,
            new,
            after,
        })
    }

    /// The lines of `text` that name a place the moves empty, each with the line for its new place.
    /// With `kept` the old lines all stay, and a text that says it holds both has none to swap but
    /// the choices of Nightshift's sharing block.
    fn swaps(
        &self,
        text: &str,
        (map, after): (&Moves, &BTreeSet<String>),
        kept: bool,
    ) -> Vec<Swap> {
        let archive = self.archive_root();
        let plans = self.cur("plans").unwrap_or_default();
        let staged: Vec<String> = self
            .paths("plans")
            .into_iter()
            .filter(|p| !p.is_empty() && *p != plans)
            .collect();
        let have: BTreeSet<&str> = text.lines().collect();
        let carried = have.contains(CARRIED);
        let mut out: Vec<Swap> = Vec::new();
        for line in text.lines() {
            if carried && !line.starts_with(CHOICE) {
                continue;
            }
            let now = match self.literal_now(line, map) {
                Named::Moved(now) => Some(now),
                Named::Stays => None,
                Named::Pattern => {
                    ignore_now(line, &archive).or_else(|| moved_folder_line(line, &staged, &plans))
                }
            };
            let Some(new) = now.filter(|n| !have.contains(n.as_str())) else {
                continue;
            };
            // Two lines that come to name one place need one new line between them.
            if out.iter().any(|s| s.old == line || s.new == new) {
                continue;
            }
            out.push(Swap {
                keep: !line.starts_with('#') && (kept || after.iter().any(|p| names(line, p))),
                old: line.to_owned(),
                new,
            });
        }
        // A line kept for the clones that have not migrated says where their files still are.
        let earlier = |line: &str| {
            ignore_now(line, &archive)
                .or_else(|| moved_folder_line(line, &staged, &plans))
                .is_some()
        };
        by_list_files(text, out, kept, &earlier)
    }

    /// What an ignore line, or a choice of Nightshift's sharing block, that names one path says
    /// of the moves of `map`.
    fn literal_now(&self, line: &str, map: &Moves) -> Named {
        if let Some((path, word)) = line.strip_prefix(CHOICE).and_then(|r| r.rsplit_once(' ')) {
            let now = carried(map, path);
            return if now == path {
                Named::Stays
            } else {
                Named::Moved(format!("{CHOICE}{now} {word}"))
            };
        }
        let (neg, lead, body) = taken_apart(line);
        let path = body.trim_end_matches('/');
        // Git reads a line with a folder in it from the top, as one that opens with `/`.
        let anchored = lead == "/" || (lead.is_empty() && path.contains('/'));
        if !anchored || path.is_empty() || path.contains(['*', '?', '[', '\\']) {
            return Named::Pattern;
        }
        let now = carried(map, path);
        if now != path {
            return Named::Moved(format!(
                "{neg}{lead}{}{}",
                literal(&now),
                &body[path.len()..]
            ));
        }
        // A folder that only holds moved ones is written by its pattern.
        if path.contains('/') && entry(&self.abs(path)) {
            Named::Stays
        } else {
            Named::Pattern
        }
    }

    /// The line that leaves the runtime folder out, when no line of `now` does. Rules that keep
    /// everything private unless a line lets it in leave it out already.
    fn runtime_line(&self, now: &[String]) -> Option<String> {
        let line = format!("/{}/", self.cur("runtime")?);
        let said = now.iter().any(|l| *l == line || l == "/*");
        (!said).then_some(line)
    }

    /// The lines a shared state folder needs so the plan files a shift took with it stay shared:
    /// a site that shared the staged plan records and each shift's punch list shares the record,
    /// identity, discussion and decision threads now inside each shift's folder.
    fn shared_plan_lines(&self, was: &[&str], now: &[String]) -> Vec<String> {
        let line_of = |key: &str| {
            let path = self.site.table().path_at(LAYOUT_VERSION, key)?;
            let dir = self
                .site
                .table()
                .rows()
                .iter()
                .any(|r| r.key == key && r.kind == nightshift_domain::layout::RowKind::Dir);
            Some(format!("!/{path}{}", if dir { "/" } else { "" }))
        };
        let shared = |key: &str| line_of(key).is_some_and(|l| now.contains(&l));
        let records = self
            .site
            .table()
            .path_at(LAYOUT_VERSION, "plan-records")
            .is_some_and(|r| was.contains(&format!("!/{r}/").as_str()));
        if !records || !shared("punch-list") {
            return Vec::new();
        }
        [
            "shift-identity",
            "shift-plan-record",
            "shift-discussion",
            "shift-threads",
        ]
        .iter()
        .filter_map(|k| line_of(k))
        .filter(|l| !now.contains(l))
        .collect()
    }
}

/// The lines, for the contract, the gates and the items, that say of a list's files what `line` says of the
/// one file it was; `None` for a line, or a choice of Nightshift's sharing block, that names no such file.
fn list_lines(line: &str) -> Option<[String; 3]> {
    let choice = line.strip_prefix(CHOICE).and_then(|r| r.rsplit_once(' '));
    let folder = |path: &str| {
        path.strip_suffix(ONE_FILE_LIST)?
            .strip_suffix('/')
            .map(str::to_owned)
    };
    if let Some((path, word)) = choice {
        let folder = folder(path)?;
        return Some(
            [CONTRACT_FILE, GATES_FILE, ITEMS_FOLDER]
                .map(|n| format!("{CHOICE}{folder}/{n} {word}")),
        );
    }
    let folder = folder(line).filter(|_| !line.starts_with('#'))?;
    Some([
        format!("{folder}/{CONTRACT_FILE}"),
        format!("{folder}/{GATES_FILE}"),
        format!("{folder}/{ITEMS_FOLDER}/"),
    ])
}

/// The line that says of a list's gates what `line` says of its contract; `None` for a line, or a choice
/// of Nightshift's sharing block, that names no contract.
fn gates_line(line: &str) -> Option<String> {
    let of = |path: &str| {
        let folder = path.strip_suffix(CONTRACT_FILE)?.strip_suffix('/')?;
        Some(format!("{folder}/{GATES_FILE}"))
    };
    if let Some((path, word)) = line.strip_prefix(CHOICE).and_then(|r| r.rsplit_once(' ')) {
        return Some(format!("{CHOICE}{} {word}", of(path)?));
    }
    of(line).filter(|_| !line.starts_with('#'))
}

/// `swaps` of the lines of `text`, with each line that comes to name a list's one file written for the
/// files the list is split into. A line that names an `earlier` place, and is not swapped, stays as it is.
fn by_list_files(
    text: &str,
    mut swaps: Vec<Swap>,
    kept: bool,
    earlier: &dyn Fn(&str) -> bool,
) -> Vec<Swap> {
    let have: BTreeSet<&str> = text.lines().collect();
    for line in text.lines() {
        if let Some(gates) = gates_line(line).filter(|g| !have.contains(g.as_str())) {
            swaps.extend(
                [(line.to_owned(), false), (gates, true)].map(|(new, keep)| Swap {
                    old: line.to_owned(),
                    new,
                    keep,
                }),
            );
            continue;
        }
        let at = swaps.iter().position(|s| s.old == line);
        let Some(lines) = list_lines(at.map_or(line, |at| &swaps[at].new)) else {
            continue;
        };
        if at.is_none() && earlier(line) {
            continue;
        }
        let keep = at.map_or(kept && !line.starts_with('#'), |at| swaps.remove(at).keep);
        for new in lines {
            if !have.contains(new.as_str()) && swaps.iter().all(|s| s.new != new) {
                swaps.push(Swap {
                    old: line.to_owned(),
                    new,
                    keep,
                });
            }
        }
    }
    swaps
}

/// Whether other clones read the ignore file `file`, which reads `text` without an unfinished
/// apply's hold: the repository they share carries it. Their private files are where they were
/// until each of them migrates, so every line that covers an earlier place stays. One Git
/// cannot be asked about is taken for shared.
fn read_by_clones(repo: &Repo, file: &str, text: &str) -> bool {
    let path = [repo.from_top(file)];
    repo.online
        && sharing::ignored_with(repo, text, &path, &[])
            .map_or(true, |ignored| !ignored.contains(&path[0]))
}

/// What an ignore line that names one path says of the moves.
enum Named {
    /// The path moves; the line for its new place.
    Moved(String),
    /// The path stays where it is.
    Stays,
    /// The line names a pattern, or a path nothing is at.
    Pattern,
}

/// The lines that keep private every file Git ignores under the ignore file `was` and would show
/// at its new place under `now`: the topmost folder that holds only private files, or the file.
fn exposed(placed: &Placed<'_>, was: &str, now: &str) -> Result<Vec<String>, String> {
    let repo = &placed.repo;
    let place = |p: &str| carried(placed.map, p);
    let files: Vec<(&String, String)> = placed
        .files
        .iter()
        .map(|file| (file, place(file)))
        .chain(placed.new.iter().map(|(from, file)| (from, file.clone())))
        .collect();
    let paths: Vec<String> = files.iter().map(|(from, _)| repo.from_top(from)).collect();
    let moved: Vec<String> = files.iter().map(|(_, at)| repo.from_top(at)).collect();
    let (private, still) = std::thread::scope(|scope| {
        let private = scope.spawn(|| sharing::ignored_with(repo, was, &paths, &[]));
        let still = sharing::ignored_moved(repo, now, &moved, &place);
        (private.join().expect("no question of Git panics"), still)
    });
    let (private, still) = (private?, still?);
    // Each folder once the moves are made, with whether every file below it is private.
    let mut closed: BTreeMap<String, bool> = BTreeMap::new();
    let mut shown: Vec<String> = Vec::new();
    for (((_, at), path), moved) in files.into_iter().zip(&paths).zip(&moved) {
        let kept = private.contains(path);
        let mut dir = at.as_str();
        while let Some(cut) = dir.rfind('/') {
            dir = &dir[..cut];
            *closed.entry(dir.to_owned()).or_insert(true) &= kept;
        }
        if kept && !still.contains(moved) {
            shown.push(at);
        }
    }
    let lines: BTreeSet<String> = shown
        .into_iter()
        .map(|file| {
            let top = file
                .match_indices('/')
                .map(|(i, _)| &file[..i])
                .find(|d| closed.get(*d) == Some(&true));
            top.map_or_else(
                || format!("/{}", literal(&file)),
                |d| format!("/{}/", literal(d)),
            )
        })
        .collect();
    Ok(lines.into_iter().collect())
}

/// An ignore line as its `!`, what anchors it (`/`, `**/` or nothing) and the rest.
fn taken_apart(line: &str) -> (&str, &str, &str) {
    let (neg, body) = line.strip_prefix('!').map_or(("", line), |b| ("!", b));
    for lead in ["/", "**/"] {
        if let Some(b) = body.strip_prefix(lead) {
            return (neg, lead, b);
        }
    }
    (neg, "", body)
}

/// Whether the ignore line `line` names `path`, or a folder above it. Git matches a line with no
/// folder in it, or that opens with `**/`, at any depth.
fn names(line: &str, path: &str) -> bool {
    let (_, lead, body) = taken_apart(line);
    let want: Vec<&str> = body.trim_end_matches('/').split('/').collect();
    let have: Vec<&str> = path.split('/').collect();
    let fits = |at: usize| {
        have.len() >= at + want.len() && want.iter().zip(&have[at..]).all(|(w, h)| glob_match(w, h))
    };
    if lead == "**/" || (lead.is_empty() && want.len() == 1) {
        (0..have.len()).any(fits)
    } else {
        fits(0)
    }
}

/// A Git ignore line that names a layout-3 path, written for the path it names in layout 4:
/// `runs/` is `shifts/`, a `run/` folder is `runtime/`, `helpers/` is `agents/`, and a filed
/// shift's `<group>/runs/<name>/` is its own folder under the archive root `archive`.
fn ignore_now(line: &str, archive: &str) -> Option<String> {
    let (neg, lead, body) = taken_apart(line);
    if body.is_empty() || body.starts_with('#') {
        return None;
    }
    let mut segs: Vec<String> = body.split('/').map(str::to_owned).collect();
    let anywhere =
        lead == "**/" || (lead.is_empty() && body.trim_end_matches('/').find('/').is_none());
    if anywhere && segs[0] == LAYOUT_3_AGENTS_FOLDER {
        rename_inside(&mut segs, 0);
    } else if let Some(at) = shift_root(&mut segs, archive) {
        rename_inside(&mut segs, at);
    }
    let now = format!("{neg}{lead}{}", segs.join("/"));
    (now != line).then_some(now)
}

/// The segments `segs` of a path with the layout-3 name of the folder that holds the shifts, or
/// of the runtime folder, written as it is now; where the path goes on inside a shift's folder.
fn shift_root(segs: &mut Vec<String>, archive: &str) -> Option<usize> {
    if segs[0] == LAYOUT_3_SHIFTS_FOLDER {
        SHIFTS_FOLDER.clone_into(&mut segs[0]);
        return Some(2);
    }
    if segs[0] == LAYOUT_3_RUNTIME_FOLDER {
        RUNTIME_FOLDER.clone_into(&mut segs[0]);
        return None;
    }
    let arch: Vec<&str> = archive.split('/').filter(|s| !s.is_empty()).collect();
    if arch.is_empty() || segs.len() <= arch.len() + 1 || segs[..arch.len()] != arch[..] {
        return None;
    }
    let group = arch.len() + 1;
    if segs[group] == LAYOUT_3_SHIFTS_FOLDER && segs.len() > group + 1 {
        segs.drain(group..group + 2);
    }
    Some(group)
}

/// A Git ignore line that names a folder an earlier layout kept, one of `old`, written for the
/// folder `now` that holds it in layout 4.
fn moved_folder_line(line: &str, old: &[String], now: &str) -> Option<String> {
    let (neg, lead, body) = taken_apart(line);
    let (path, slash) = body.strip_suffix('/').map_or((body, ""), |p| (p, "/"));
    old.iter()
        .any(|o| o == path)
        .then(|| format!("{neg}{lead}{now}{slash}"))
}

/// The runtime and agents folders at `at` of a path's segments, renamed, and the runtime folder
/// inside an agent's folder below them.
fn rename_inside(segs: &mut [String], at: usize) {
    let Some(seg) = segs.get_mut(at) else { return };
    if seg == LAYOUT_3_RUNTIME_FOLDER {
        RUNTIME_FOLDER.clone_into(seg);
    } else if seg == LAYOUT_3_AGENTS_FOLDER {
        AGENTS_FOLDER.clone_into(seg);
        if let Some(inner) = segs.get_mut(at + 2) {
            if inner == LAYOUT_3_RUNTIME_FOLDER {
                RUNTIME_FOLDER.clone_into(inner);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ignore_line_follows_each_folder_it_names() {
        let cases = [
            ("/run/", Some("/runtime/")),
            ("run/", Some("runtime/")),
            ("**/run/", Some("**/runtime/")),
            ("**/helpers/*/run/", Some("**/agents/*/runtime/")),
            ("/runs/*/run/", Some("/shifts/*/runtime/")),
            ("/runs/*/receipts/*.log", Some("/shifts/*/receipts/*.log")),
            ("!/runs/", Some("!/shifts/")),
            (
                "/runs/*/helpers/*/run/",
                Some("/shifts/*/agents/*/runtime/"),
            ),
            ("/archive/*/runs/*/run/", Some("/archive/*/runtime/")),
            ("/archive/*/runs/*/helpers/", Some("/archive/*/agents/")),
            ("/archive/*/run/", Some("/archive/*/runtime/")),
            ("**/receipts/size01/", None),
            ("/receipts/*.log", None),
            ("work/", None),
            ("# a comment about runs/", None),
        ];
        for (line, want) in cases {
            assert_eq!(ignore_now(line, "archive").as_deref(), want, "{line}");
        }
    }

    #[test]
    fn an_old_line_stays_beside_the_new_one_while_records_stay_there() {
        let swaps = [
            Swap {
                old: "/runs/*/run/".into(),
                new: "/shifts/*/runtime/".into(),
                keep: false,
            },
            Swap {
                old: "/archive/*/runs/*/run/".into(),
                new: "/archive/*/runtime/".into(),
                keep: true,
            },
        ];
        let text = "work/\r\n/runs/*/run/\r\n/archive/*/runs/*/run/";
        let now = swapped(text, &swaps, &["/x/".to_owned()]);
        assert_eq!(
            now,
            "work/\r\n/shifts/*/runtime/\r\n/archive/*/runs/*/run/\n/archive/*/runtime/\n/x/\n"
        );
        assert_eq!(swapped(&now, &swaps, &["/x/".to_owned()]), now);
    }

    #[test]
    fn an_old_line_of_the_sharing_block_stays_after_it() {
        let swap = |old: &str, new: &str, keep| Swap {
            old: old.into(),
            new: new.into(),
            keep,
        };
        let swaps = [
            swap(
                "# choice runs/a/x.md personal",
                "# choice shifts/a/x.md personal",
                false,
            ),
            swap("/runs/a/x.md", "/shifts/a/x.md", true),
        ];
        let text = format!(
            "/mine\n{BEGIN}\n{}\n{}\n{END}\n/last\n",
            swaps[0].old, swaps[1].old
        );
        let now = swapped(&text, &swaps, &[]);
        assert_eq!(
            now,
            format!(
                "/mine\n{BEGIN}\n{}\n{}\n{END}\n/runs/a/x.md\n/last\n",
                swaps[0].new, swaps[1].new
            )
        );
        assert_eq!(swapped(&now, &swaps, &[]), now);
    }

    #[test]
    fn the_hold_comes_off_as_it_went_on() {
        let text = "/*\n!/rules.json\n";
        assert!(held(&holding(text)));
        assert_eq!(released(&holding(text)), text);
        assert_eq!(released(&holding("")), "");
    }

    #[test]
    fn a_line_names_what_git_would_match_with_it() {
        assert!(names("/archive/*/runs/*/run/", "archive/g/runs/a/run/x"));
        assert!(!names("/archive/*/runs/*/run/", "archive/g/runtime/x"));
        assert!(names("run/", "a/b/run/x"));
        assert!(names("**/receipts/*.log", "shifts/a/receipts/x.log"));
        assert!(!names("/run/", "a/run/x"));
    }
}
