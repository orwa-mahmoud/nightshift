//! What of Nightshift points to an agent's session: a shift that it worked, and a decision that names it.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use nightshift_domain::agent_sessions::ids_in;
use nightshift_domain::decision;
use nightshift_domain::layout::LayoutTable;
use nightshift_domain::shift_records::listed_shift_id;
use serde_json::{json, Value};

use crate::app::contract::value;
use crate::app::projects::{State, Summary};
use crate::app::records::{
    agents_of, filed_shifts, folder_names, in_folder, layout, shared, title_at, RecordError,
};
use crate::app::shifts;
use crate::kept::Kept;
use crate::project::workspace::records_folder;
use crate::record::decisions::{self, DECISIONS};
use crate::system::fs;

/// The records of a shift, and of each of its agents, that say in their text which sessions worked it.
const NAMING: [&str; 4] = ["session", "worker", "usage", "item-sessions"];
/// The folder of the records that each bear the name of the session that wrote it.
const EVENTS: &str = "events";

/// One thing that points to a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointer {
    /// The contract's word for what it is.
    kind: &'static str,
    project: String,
    id: String,
    title: String,
    /// It is a shift that is not over.
    is_open_shift: bool,
}

impl Pointer {
    pub fn json(&self) -> Value {
        json!({ "kind": self.kind, "projectId": self.project, "id": self.id, "title": self.title })
    }
}

/// What points to each session, by the session's id.
#[derive(Default)]
pub struct Pointers(BTreeMap<String, Vec<Pointer>>);

/// The sessions each record of a folder names.
type Named = Vec<(Pointer, Vec<String>)>;

impl Pointers {
    /// Of every project on the list whose records can be read.
    pub fn of(projects: &[Summary]) -> Self {
        let mut all = Self::default();
        for project in projects.iter().filter(|p| p.state == State::Ready) {
            match of_project(project) {
                Ok(named) => named.into_iter().for_each(|(by, ids)| all.add(&by, ids)),
                Err(why) => eprintln!(
                    "ns: which sessions the records of {} name could not be read: {why}",
                    project.path
                ),
            }
        }
        all
    }

    fn add(&mut self, by: &Pointer, ids: Vec<String>) {
        for id in ids {
            let all = self.0.entry(id).or_default();
            if !all.contains(by) {
                all.push(by.clone());
            }
        }
    }

    /// Whether a shift that is not over names `session`.
    pub fn is_of_open_shift(&self, session: &str) -> bool {
        self.to(session).iter().any(|by| by.is_open_shift)
    }

    pub fn to(&self, session: &str) -> &[Pointer] {
        self.0.get(session).map_or(&[], Vec::as_slice)
    }
}

fn of_project(project: &Summary) -> Result<Named, RecordError> {
    let table = layout()?;
    let path = Path::new(&project.path);
    let records = records_folder(path);
    let live = records.join(shared(table, "shifts")?);
    let mut folders: Vec<(String, PathBuf)> = folder_names(&live)?
        .into_iter()
        .map(|name| (listed_shift_id(None, &name), live.join(name)))
        .collect();
    folders.extend(
        filed_shifts(table, path)?
            .into_iter()
            .map(|filed| (filed.id(), filed.dir)),
    );
    let open: HashSet<String> = shifts::open(path)?.into_iter().collect();
    let shift = value("SESSION_POINTERS", "shift");
    let mut named = Vec::new();
    for (id, folder) in folders {
        let mut of_this = of_shift(table, &project.id, &id, &folder)?;
        for (by, _) in &mut of_this {
            by.is_open_shift = by.kind == shift && open.contains(&by.id);
        }
        named.extend(of_this);
    }
    named.extend(of_decisions(&project.id, &records.join(DECISIONS)));
    Ok(named)
}

/// What the shift in `folder` and its decisions name. It is read again only once the folder changed.
fn of_shift(
    table: &LayoutTable,
    project: &str,
    id: &str,
    folder: &Path,
) -> Result<Named, RecordError> {
    static READ: Kept<PathBuf, Named> = Kept::new();
    READ.or_read_if_told(folder.to_path_buf(), folder, || {
        let mut ids = Vec::new();
        let agents = agents_of(folder)?.into_iter().map(|(_, _, folder)| folder);
        for worked in std::iter::once(folder.to_path_buf()).chain(agents) {
            for key in NAMING {
                add_named_in(&in_folder(table, &worked, key)?, &mut ids);
            }
            for written in fs::paths_in(in_folder(table, &worked, EVENTS)?).unwrap_or_default() {
                let name = written.file_name().unwrap_or_default().to_string_lossy();
                ids.extend(ids_in(&name).map(str::to_owned));
            }
        }
        ids.sort();
        ids.dedup();
        let shift = Pointer {
            kind: value("SESSION_POINTERS", "shift"),
            project: project.to_owned(),
            id: id.to_owned(),
            title: title_at(table, folder)?.unwrap_or_else(|| id.to_owned()),
            is_open_shift: false,
        };
        let mut named = vec![(shift, ids)];
        named.extend(of_decisions(project, &folder.join(DECISIONS)));
        Ok(named)
    })
}

/// Adds the ids in the text of the file at `path`, or of each file in that folder. What is
/// not there, or is no text, names none.
fn add_named_in(path: &Path, ids: &mut Vec<String>) {
    let files = fs::paths_in(path).unwrap_or_else(|_| vec![path.to_path_buf()]);
    for file in files {
        if let Ok(text) = fs::read_to_string(&file) {
            ids.extend(ids_in(&text).map(str::to_owned));
        }
    }
}

fn of_decisions(project: &str, folder: &Path) -> Named {
    decisions::files_in(folder)
        .into_iter()
        .filter_map(|file| {
            let text = fs::read_to_string(&file).ok()?;
            let ids: Vec<String> = ids_in(&text).map(str::to_owned).collect();
            let by = Pointer {
                kind: value("SESSION_POINTERS", "decision"),
                project: project.to_owned(),
                id: decisions::id_of(&file)?,
                title: decision::title(&text),
                is_open_shift: false,
            };
            (!ids.is_empty()).then_some((by, ids))
        })
        .collect()
}
