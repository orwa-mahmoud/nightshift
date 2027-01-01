//! What a project's filed shifts were and what every shift spent: the archive's history index, its
//! condensed subjects, and time and tokens from each shift's sessions. A record that cannot be read
//! is reported to the log and left out, so one damaged file never hides the rest.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::at_once;
use crate::planning::plan_record;
use nightshift_domain::archive::is_known_id;
use nightshift_domain::delivery::{self, Coverage, Delivery};
use nightshift_domain::history_index::{self, FiledShift};
use nightshift_domain::layout::{
    LayoutTable, HISTORY_DELIVERY_FOLDER, HISTORY_INDEX_FILE, HISTORY_SUBJECTS_FOLDER,
    LEGACY_HISTORY_HEADING, LEGACY_HISTORY_INDEX_FILE,
};
use nightshift_domain::naming::{keys, short_name};
use nightshift_domain::session_spend;
use nightshift_domain::shift_records::{punch_title, Model, Tokens};
use nightshift_domain::usage_rollup::{self, Filter, Overview, Place, Placed};

use crate::project::site::Site;
use crate::project::workspace::records_folder;
use crate::shift::gate_usage;
use crate::shift::shift_spend;

use super::projects::{self, State, Summary};
use super::records::{
    archive_root, file_names, filed_shifts, folder_names, has_extension, in_folder, layout,
    list_text, shared, text, unreadable, Filed, RecordError,
};
use super::timeline::is_receipt;

/// One project's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    /// The index file the entries were read from, relative to the project.
    pub index_path: Option<String>,
    pub entries: Vec<Entry>,
    /// What each condensed shift delivered, the newest folder first.
    pub summaries: Vec<Summarized>,
    pub condensed: Option<String>,
    /// Each condensed subject's name and text.
    pub subjects: Vec<(String, String)>,
    pub usage: Overview,
}

/// A filed shift's index entry, and its id in the app while its own records are still there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub shift: FiledShift,
    pub records: Option<String>,
}

/// A shift's delivery summary, with how far it covers what the shift completed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summarized {
    /// The shift's archive folder.
    pub folder: String,
    /// The summary's file, relative to the project.
    pub path: String,
    pub delivery: Delivery,
    pub coverage: Coverage,
    /// The shift's id in the app while its own records are still there.
    pub records: Option<String>,
}

/// What a read that should not hide the rest gives when it fails: nothing, and a log line.
fn kept<T: Default>(what: &str, read: Result<T, RecordError>) -> T {
    read.unwrap_or_else(|e| {
        eprintln!("ns ui: reading {what} for the history failed: {e:?}");
        T::default()
    })
}

/// The person who last started the shift whose folder is `dir`, as its record names them, on
/// whichever computer; `None` when no name was recorded.
pub(super) fn started_by(table: &LayoutTable, dir: &Path) -> Option<String> {
    let record = kept(
        "a shift's record",
        in_folder(table, dir, "shift-plan-record").map(Some),
    )?;
    plan_record::lines(&record)
        .into_iter()
        .rev()
        .find(|line| line.action == plan_record::STARTED && line.who.person != plan_record::UNKNOWN)
        .map(|line| line.who.person)
}

/// The session lines of the receipt file `name`: its ledger once the shift keeps one, which the
/// runtime owns, else the copy in the receipt.
pub(super) fn receipt_lines(receipts: &Path, ledgers: &Path, name: &str) -> Vec<String> {
    let owned = |lines: Vec<&str>| lines.into_iter().map(str::to_owned).collect();
    match kept(
        "a session ledger",
        text(&ledgers.join(format!("{name}.tsv"))),
    ) {
        Some(text) => owned(session_spend::lines_from_ledger(&text)),
        None => kept("a receipt", text(&receipts.join(name)))
            .map_or_default(|t| owned(session_spend::lines_from_receipt(&t))),
    }
}

/// Each item's session lines: its ledger once the shift keeps one, else the copy in its receipt.
fn sessions_of_receipts(
    table: &LayoutTable,
    dir: &Path,
) -> Result<(Vec<String>, Vec<String>), RecordError> {
    let receipts = in_folder(table, dir, "receipts")?;
    let ledgers = in_folder(table, dir, "item-sessions")?;
    let skipped = super::timeline::receipts_pages(table)?;
    let mut lines = Vec::new();
    let mut held = Vec::new();
    for name in file_names(&receipts, |n| is_receipt(n, &skipped))? {
        held.push(format!("{name}.tsv"));
        lines.extend(receipt_lines(&receipts, &ledgers, &name));
    }
    Ok((lines, held))
}

/// The session lines kept with the shift whose folder is `dir`: each item's ledger once it keeps
/// one, else the copy in its receipt, and a ledger whose receipt is not written yet.
pub(super) fn kept_sessions(table: &LayoutTable, dir: &Path) -> Result<Vec<String>, RecordError> {
    let (mut lines, held) = sessions_of_receipts(table, dir)?;
    let ledgers = in_folder(table, dir, "item-sessions")?;
    for name in file_names(&ledgers, |n| has_extension(n, "tsv") && !n.starts_with('.'))? {
        if held.contains(&name) {
            continue;
        }
        if let Some(body) = text(&ledgers.join(&name))? {
            lines.extend(
                session_spend::lines_from_ledger(&body)
                    .into_iter()
                    .map(str::to_owned),
            );
        }
    }
    Ok(lines)
}

/// A shift's session lines, every item's.
fn session_lines(table: &LayoutTable, dir: &Path) -> Vec<String> {
    kept(
        &format!("the sessions of {}", dir.display()),
        kept_sessions(table, dir),
    )
}

/// All that the shift in `dir` and its agents spent, on its items and beside them, by host and
/// model; `lines` are their sessions.
fn spent(table: &LayoutTable, dir: &Path, lines: &[&str]) -> Vec<(Model, Tokens)> {
    let read = shift_spend::by_model(table, dir, lines);
    kept("a shift's usage", read.map_err(|e| unreadable(dir, &e)))
}

/// The lines of what the live shift `name` and its agents have in hand.
fn lines_in_hand(project: &Path, name: &str) -> Vec<String> {
    match Site::open(project, Some(name.to_owned())) {
        Ok(site) => gate_usage::all_in_hand(&site)
            .into_iter()
            .map(|own| own.line)
            .collect(),
        Err(e) => {
            eprintln!("ns ui: what the shift {name} has in hand could not be read: {e:?}");
            Vec::new()
        }
    }
}

/// What the folder of one shift says of the work on it.
#[derive(Clone)]
struct Worked {
    teammate: Option<String>,
    title: Option<String>,
    /// Its session lines, every item's.
    lines: Vec<String>,
    /// What `lines` and the work beside the items spent.
    spent: Vec<(Model, Tokens)>,
}

/// [`Worked`] of the shift in `dir`, read again once something in that folder changed. One with a
/// record that cannot be read is read each time, and that record is left out.
fn worked_in(table: &LayoutTable, dir: &Path) -> Worked {
    fn refs(lines: &[String]) -> Vec<&str> {
        lines.iter().map(String::as_str).collect()
    }
    static READ: crate::kept::Kept<PathBuf, Worked> = crate::kept::Kept::new();
    let with = |lines: Vec<String>, spent| Worked {
        teammate: started_by(table, dir),
        title: punch_title(punch_list(table, dir).as_deref()),
        lines,
        spent,
    };
    let read = || {
        let lines = kept_sessions(table, dir)?;
        let spent = shift_spend::by_model(table, dir, &refs(&lines));
        spent
            .map(|spent| with(lines, spent))
            .map_err(|e| unreadable(dir, &e))
    };
    READ.or_read(dir.to_path_buf(), dir, |_| true, read)
        .unwrap_or_else(|_| {
            let lines = session_lines(table, dir);
            let spent = spent(table, dir, &refs(&lines));
            with(lines, spent)
        })
}

fn sessions_of(project: &Summary) -> Vec<Placed> {
    let path = Path::new(&project.path);
    let read = || -> Result<Vec<Placed>, RecordError> {
        let table = layout()?;
        let root = records_folder(path);
        let shifts = shared(table, "shifts")?;
        let mut dirs: Vec<(String, String, std::path::PathBuf, bool)> =
            folder_names(&root.join(&shifts))?
                .into_iter()
                .map(|n| (n.clone(), n.clone(), root.join(&shifts).join(n), false))
                .collect();
        for filed in kept("the archive", filed_shifts(table, path)) {
            let name = kept("a filed shift's name", filed.live_name(table).map(Some))
                .unwrap_or_else(|| filed.name.clone());
            dirs.push((name, filed.id(), filed.dir, true));
        }
        let mut worked = Vec::new();
        // A shift part of which is filed already has the same sessions in both places.
        let mut counted = HashSet::new();
        for (name, id, dir, filed) in dirs {
            let own = worked_in(table, &dir);
            let at = Place {
                project_id: project.id.clone(),
                project_name: project.name.clone(),
                shift: name,
                shift_id: id,
                shift_title: own.title,
                filed,
                teammate: own.teammate,
            };
            let mut lines = own.lines;
            let kept_lines = lines.len();
            if !filed {
                lines.extend(lines_in_hand(path, &at.shift));
            }
            let found = lines.len();
            lines.retain(|line| !counted.contains(&(at.shift.clone(), line.clone())));
            let is_whole = lines.len() == found;
            counted.extend(lines.iter().map(|line| (at.shift.clone(), line.clone())));
            let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
            let sessions = session_spend::dedupe(&refs);
            let all = match is_whole {
                true if found == kept_lines => own.spent,
                true => spent(table, &dir, &refs),
                false => Vec::new(),
            };
            worked.push((at, sessions, all));
        }
        let mut out = Vec::new();
        for (at, sessions, all) in &worked {
            // An item another shift took over has its receipt, and its earlier sessions, there.
            let elsewhere = worked
                .iter()
                .filter(|(other, _, _)| other.shift != at.shift)
                .map(|(_, theirs, _)| session_spend::spent_by(&at.shift, theirs))
                .fold(Tokens::default(), Tokens::plus);
            let beside = session_spend::beside_items(&at.shift, all, sessions, elsewhere);
            out.extend(
                sessions
                    .iter()
                    .chain(&beside)
                    .map(|s| usage_rollup::place(s, at)),
            );
        }
        Ok(out)
    };
    kept(&format!("the shifts of {}", project.path), read())
}

/// The history index's text and the file it came from.
fn index_text(archive: &Path) -> Result<Option<(String, std::path::PathBuf)>, RecordError> {
    let current = archive.join(HISTORY_INDEX_FILE);
    if let Some(text) = text(&current)? {
        return Ok(Some((text, current)));
    }
    let older = archive.join(LEGACY_HISTORY_INDEX_FILE);
    Ok(text(&older)?
        .filter(|t| t.starts_with(LEGACY_HISTORY_HEADING))
        .map(|t| (t, older)))
}

fn subjects(archive: &Path) -> Vec<(String, String)> {
    let folder = archive.join(HISTORY_SUBJECTS_FOLDER);
    kept(
        "the history subjects",
        file_names(&folder, |n| has_extension(n, "md")),
    )
    .into_iter()
    .filter_map(|name| {
        let text = kept("a history subject", text(&folder.join(&name)))?;
        let subject = Path::new(&name).file_stem()?.to_string_lossy().into_owned();
        Some((subject, text))
    })
    .collect()
}

/// A filed shift and the identity its folder records.
type Kept = (Filed, Option<String>);
/// Whether an index entry is about a filed shift.
type Same<'a> = &'a dyn Fn(&FiledShift, &Kept) -> bool;

/// `filed` with the identity its folder records.
fn with_identity(filed: Filed) -> Result<Kept, RecordError> {
    let identity = filed.identity()?;
    Ok((filed, identity))
}

/// The shifts whose own records the archive still holds, each with the identity it records.
fn kept_shifts(project: &Path) -> Vec<Kept> {
    let found = layout().and_then(|table| filed_shifts(table, project));
    kept("the archive", found)
        .into_iter()
        .map(|filed| {
            let identity = kept("a shift's identity", filed.identity());
            (filed, identity)
        })
        .collect()
}

/// The index `entries`, each with the filed shift whose records it is about, which no two share: the
/// one with its identity, since a folder may have been renamed since, else one in its folder that no
/// identity tells apart from it, the one named as its title first, else the one its evidence is
/// in, the one its evidence names inside a shared folder first. An entry may open with the shift's
/// identity in place of its folder. Several shifts may share a folder.
fn entries_of(entries: Vec<FiledShift>, shifts: &[Kept]) -> Vec<Entry> {
    let same_id = |e: &FiledShift, (_, id): &Kept| {
        id.as_deref().is_some_and(|id| {
            is_known_id(id) && (e.shift_id.as_deref() == Some(id) || e.folder == id)
        })
    };
    let told_apart = |e: &FiledShift, id: &Option<String>| {
        id.as_deref().is_some_and(is_known_id) && e.shift_id.as_deref().is_some_and(is_known_id)
    };
    let same_folder =
        |e: &FiledShift, (filed, id): &Kept| filed.archive == e.folder && !told_apart(e, id);
    let evidence_names = |e: &FiledShift, folder: &str| {
        e.field("evidence").is_some_and(|named| {
            named
                .split(['/', ' ', '(', ')', '[', ']', '{', '}', ',', ';', '`'])
                .any(|part| part == folder)
        })
    };
    let same_evidence = |e: &FiledShift, (filed, id): &Kept| {
        !told_apart(e, id) && evidence_names(e, &filed.archive)
    };
    let same_place =
        |e: &FiledShift, of: &Kept| same_evidence(e, of) && evidence_names(e, &of.0.name);
    // Earlier releases cut a long title inside a word, and kept its English letters alone.
    let named_after = |name: &str, title: &str| {
        name == short_name(title) || keys(title).iter().any(|key| key == name)
    };
    let same_name =
        |e: &FiledShift, of: &Kept| same_folder(e, of) && named_after(&of.0.name, &e.title);
    let ways: [Same; 5] = [
        &same_id,
        &same_name,
        &same_folder,
        &same_place,
        &same_evidence,
    ];
    let mut own: Vec<Option<usize>> = vec![None; entries.len()];
    for same in ways {
        for (at, entry) in entries.iter().enumerate() {
            if own[at].is_none() {
                own[at] = (0..shifts.len())
                    .find(|i| !own.contains(&Some(*i)) && same(entry, &shifts[*i]));
            }
        }
    }
    entries
        .into_iter()
        .zip(own)
        .map(|(shift, own)| Entry {
            records: own.map(|i| shifts[i].0.id()),
            shift,
        })
        .collect()
}

/// The folder of each filed shift of `project` that no entry of the history index is about,
/// relative to its records folder.
///
/// # Errors
/// The archive, its index or a shift's identity cannot be read.
pub fn without_entry(project: &Path) -> Result<Vec<String>, RecordError> {
    let table = layout()?;
    let shifts = filed_shifts(table, project)?
        .into_iter()
        .map(with_identity)
        .collect::<Result<Vec<Kept>, RecordError>>()?;
    let entries = index_text(&archive_root(table, project)?)?
        .map_or_default(|(text, _)| history_index::parse(&text).0);
    let covered: HashSet<String> = entries_of(entries, &shifts)
        .into_iter()
        .filter_map(|entry| entry.records)
        .collect();
    let root = records_folder(project);
    Ok(shifts
        .iter()
        .filter(|(filed, _)| !covered.contains(&filed.id()))
        .map(|(filed, _)| super::records::relative(&root, &filed.dir))
        .collect())
}

/// The list of the shift whose folder is `dir`; `None` without one.
fn punch_list(table: &LayoutTable, dir: &Path) -> Option<String> {
    kept(
        "a shift's punch list",
        in_folder(table, dir, "punch-list").and_then(|list| list_text(&list)),
    )
}

/// The items the filed shift's own list has ticked, each `(id, label)`; `None` without a list.
fn completed(filed: &Filed) -> Option<Vec<(String, String)>> {
    let table = kept("the layout table", layout().map(Some))?;
    Some(delivery::completed(&punch_list(table, &filed.dir)?))
}

/// The delivery summaries the archive keeps, the newest folder first.
fn summaries(project: &Path, archive: &Path, shifts: &[Kept]) -> Vec<Summarized> {
    let folder = archive
        .join(HISTORY_SUBJECTS_FOLDER)
        .join(HISTORY_DELIVERY_FOLDER);
    let names = file_names(&folder, |n| has_extension(n, "md"));
    let mut out: Vec<Summarized> = kept("the delivery summaries", names)
        .into_iter()
        .filter_map(|name| {
            let file = folder.join(&name);
            let delivery = delivery::parse(&kept("a delivery summary", text(&file))?);
            let folder = Path::new(&name).file_stem()?.to_string_lossy().into_owned();
            let own = shifts.iter().find(|(f, _)| f.archive == folder);
            // The summary is the folder's, and so are the items of every shift in it.
            let done: Vec<_> = shifts
                .iter()
                .filter(|(f, _)| f.archive == folder)
                .filter_map(|(filed, _)| completed(filed))
                .collect();
            let done = (!done.is_empty()).then(|| done.concat());
            Some(Summarized {
                path: super::records::relative(project, &file),
                coverage: delivery.coverage(done.as_deref()),
                records: own.map(|(filed, _)| filed.id()),
                folder,
                delivery,
            })
        })
        .collect();
    out.reverse();
    out
}

/// The history of project `id`; `None` for no such project. A project not set up has none yet.
///
/// # Errors
/// The project list cannot be read.
pub fn of(id: &str) -> Result<Option<(Summary, History)>, String> {
    let Some(project) = projects::by_id(id)? else {
        return Ok(None);
    };
    if project.state != State::Ready {
        let empty = History {
            index_path: None,
            entries: Vec::new(),
            summaries: Vec::new(),
            condensed: None,
            subjects: Vec::new(),
            usage: usage_rollup::roll_up(&[]),
        };
        return Ok(Some((project, empty)));
    }
    let archive = layout()
        .and_then(|t| archive_root(t, Path::new(&project.path)))
        .map_err(|e| format!("{e:?}"))?;
    let index = kept("the history index", index_text(&archive));
    let index_path = index
        .as_ref()
        .map(|(_, file)| super::records::relative(Path::new(&project.path), file));
    let (entries, condensed) =
        index.map_or_else(|| (Vec::new(), None), |(t, _)| history_index::parse(&t));
    let usage = usage_rollup::roll_up(&sessions_of(&project));
    let path = Path::new(&project.path);
    let shifts = kept_shifts(path);
    let summaries = summaries(path, &archive, &shifts);
    Ok(Some((
        project,
        History {
            index_path,
            entries: entries_of(entries, &shifts),
            summaries,
            condensed,
            subjects: subjects(&archive),
            usage,
        },
    )))
}

/// Usage across every ready project, narrowed by `filter`.
///
/// # Errors
/// The project list cannot be read.
pub fn overview(filter: &Filter) -> Result<Overview, String> {
    let (_, all) = projects::list()?;
    let ready: Vec<&Summary> = all.iter().filter(|p| p.state == State::Ready).collect();
    let sessions = at_once::each(&ready, |p| sessions_of(p)).concat();
    Ok(usage_rollup::roll_up_filtered(&sessions, filter))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filed(folder: &str, id: &str) -> Kept {
        let filed = Filed {
            archive: folder.to_owned(),
            name: folder.to_owned(),
            dir: folder.into(),
        };
        (filed, Some(id.to_owned()))
    }

    #[test]
    fn an_entry_finds_its_shift_by_an_identity_in_its_heading_or_by_its_evidence() {
        let shifts = [
            filed("2026-09-24", "unknown"),
            filed("2026-11-28-one-source-shift-3", "7fabbeb59bec2c7e"),
            filed("2026-11-28-one-source", "94a35aebf4fd908b"),
        ];
        let (entries, _) = history_index::parse(
            "# Archived shifts\n\n## 7fabbeb59bec2c7e — One source (0.42.0)\n\nhost: claude\n\n## unavailable — Clock-out integrity (0.23.0)\n\nhost: claude\nevidence: archive/2026-09-24/{punch-list.md, receipts/}\n\n## 2026-11-28-gone — Another one\n\nhost: claude · shift 0000000000000000\nevidence: 2026-11-28-one-source/\n",
        );
        let records: Vec<_> = entries_of(entries, &shifts)
            .into_iter()
            .map(|e| e.records)
            .collect();
        assert_eq!(
            records,
            [
                Some(shifts[1].0.id()),
                Some(shifts[0].0.id()),
                None::<String>
            ]
        );
    }

    #[test]
    fn an_entry_finds_its_shift_inside_a_folder_it_shares() {
        let inside = |name: &str| {
            let filed = Filed {
                archive: "2026-09-24".to_owned(),
                name: name.to_owned(),
                dir: name.into(),
            };
            (filed, None)
        };
        let shifts = [inside("day"), inside("night")];
        let (entries, _) = history_index::parse(
            "# Archived shifts\n\n## 2026-09-24/runs/night — Night tools (0.23.0)\n\nevidence: 2026-09-24/runs/night/receipts/\n",
        );
        let found = entries_of(entries, &shifts);
        assert_eq!(found[0].records, Some(shifts[1].0.id()));
    }
}
