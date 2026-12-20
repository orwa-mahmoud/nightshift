//! What a project's filed shifts were and what every shift spent: the archive's history index, its
//! condensed subjects, and time and tokens from each shift's sessions. A record that cannot be read
//! is reported to the log and left out, so one damaged file never hides the rest.

use std::path::Path;

use nightshift_domain::history_index::{self, FiledShift};
use nightshift_domain::layout::{
    HISTORY_INDEX_FILE, HISTORY_SUBJECTS_FOLDER, LEGACY_HISTORY_HEADING, LEGACY_HISTORY_INDEX_FILE,
    STATE_FOLDER,
};
use nightshift_domain::session_spend;
use nightshift_domain::usage_rollup::{self, Filter, Overview, Place, Placed};

use super::projects::{self, State, Summary};
use super::records::{
    archive_folder, file_names, folder_names, has_extension, head, in_folder, layout, shared,
    RecordError,
};
use super::timeline::is_receipt;

/// One project's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    /// The index file the entries were read from, relative to the project.
    pub index_path: Option<String>,
    pub entries: Vec<FiledShift>,
    pub condensed: Option<String>,
    /// Each condensed subject's name and text.
    pub subjects: Vec<(String, String)>,
    pub usage: Overview,
}

/// What a read that should not hide the rest gives when it fails: nothing, and a log line.
fn kept<T: Default>(what: &str, read: Result<T, RecordError>) -> T {
    read.unwrap_or_else(|e| {
        eprintln!("ns ui: reading {what} for the history failed: {e:?}");
        T::default()
    })
}

/// A teammate's name from a shift's member settings: one word on its first line.
fn member_name(text: &str) -> Option<String> {
    let line = text.lines().next().unwrap_or("").trim();
    (!line.is_empty()
        && line.chars().count() <= 200
        && !line.contains(|c: char| c.is_whitespace() || c == '/' || c == '\\'))
    .then(|| line.to_owned())
}

/// The session lines of the receipt file `name`: its ledger once the shift keeps one, which the
/// runtime owns, else the copy in the receipt.
pub(super) fn receipt_lines(receipts: &Path, ledgers: &Path, name: &str) -> Vec<String> {
    let owned = |lines: Vec<&str>| lines.into_iter().map(str::to_owned).collect();
    match kept(
        "a session ledger",
        head(&ledgers.join(format!("{name}.tsv"))),
    ) {
        Some(text) => owned(session_spend::lines_from_ledger(&text)),
        None => kept("a receipt", head(&receipts.join(name)))
            .map_or_default(|t| owned(session_spend::lines_from_receipt(&t))),
    }
}

/// A shift's session lines, every item's.
fn session_lines(table: &nightshift_domain::layout::LayoutTable, dir: &Path) -> Vec<String> {
    let read = || -> Result<Vec<String>, RecordError> {
        let receipts = in_folder(table, dir, "receipts")?;
        let ledgers = in_folder(table, dir, "item-sessions")?;
        let skipped = super::timeline::receipts_pages(table)?;
        let mut lines = Vec::new();
        for name in file_names(&receipts, |n| is_receipt(n, &skipped))? {
            lines.extend(receipt_lines(&receipts, &ledgers, &name));
        }
        Ok(lines)
    };
    kept(&format!("the sessions of {}", dir.display()), read())
}

fn sessions_of(project: &Summary) -> Vec<Placed> {
    let path = Path::new(&project.path);
    let read = || -> Result<Vec<Placed>, RecordError> {
        let table = layout()?;
        let root = path.join(STATE_FOLDER);
        let shifts = shared(&table, "shifts")?;
        let mut dirs: Vec<(String, std::path::PathBuf, bool)> = folder_names(&root.join(&shifts))?
            .into_iter()
            .map(|n| (n.clone(), root.join(&shifts).join(n), false))
            .collect();
        for filed in kept(
            "the archive",
            crate::app::records::filed_shifts(&table, path),
        ) {
            let name = kept("a filed shift's name", filed.live_name(&table).map(Some))
                .unwrap_or_else(|| filed.name.clone());
            dirs.push((name, filed.dir, true));
        }
        let mut out = Vec::new();
        for (name, dir, filed) in dirs {
            let member = kept(
                "member settings",
                head(&in_folder(&table, &dir, "member-settings")?),
            );
            let at = Place {
                project_id: project.id.clone(),
                project_name: project.name.clone(),
                shift: name,
                filed,
                teammate: member.as_deref().and_then(member_name),
            };
            let lines = session_lines(&table, &dir);
            let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
            out.extend(
                session_spend::dedupe(&refs)
                    .iter()
                    .map(|s| usage_rollup::place(s, &at)),
            );
        }
        Ok(out)
    };
    kept(&format!("the shifts of {}", project.path), read())
}

/// The history index's text and the file it came from.
fn index_text(archive: &Path) -> Option<(String, std::path::PathBuf)> {
    let current = archive.join(HISTORY_INDEX_FILE);
    if let Some(text) = kept("the history index", head(&current)) {
        return Some((text, current));
    }
    let older = archive.join(LEGACY_HISTORY_INDEX_FILE);
    kept("the older index", head(&older))
        .filter(|t| t.starts_with(LEGACY_HISTORY_HEADING))
        .map(|t| (t, older))
}

fn subjects(archive: &Path) -> Vec<(String, String)> {
    let folder = archive.join(HISTORY_SUBJECTS_FOLDER);
    kept(
        "the history subjects",
        file_names(&folder, |n| has_extension(n, "md")),
    )
    .into_iter()
    .filter_map(|name| {
        let text = kept("a history subject", head(&folder.join(&name)))?;
        let subject = Path::new(&name).file_stem()?.to_string_lossy().into_owned();
        Some((subject, text))
    })
    .collect()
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
            condensed: None,
            subjects: Vec::new(),
            usage: usage_rollup::roll_up(&[]),
        };
        return Ok(Some((project, empty)));
    }
    let archive = layout()
        .and_then(|t| archive_folder(&t, Path::new(&project.path)))
        .map(|a| Path::new(&project.path).join(STATE_FOLDER).join(a))
        .map_err(|e| format!("{e:?}"))?;
    let index = index_text(&archive);
    let index_path = index
        .as_ref()
        .map(|(_, file)| super::records::relative(Path::new(&project.path), file));
    let (entries, condensed) =
        index.map_or_else(|| (Vec::new(), None), |(t, _)| history_index::parse(&t));
    let usage = usage_rollup::roll_up(&sessions_of(&project));
    Ok(Some((
        project,
        History {
            index_path,
            entries,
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
    let sessions: Vec<Placed> = all
        .iter()
        .filter(|p| p.state == State::Ready)
        .flat_map(sessions_of)
        .collect();
    Ok(usage_rollup::roll_up_filtered(&sessions, filter))
}
