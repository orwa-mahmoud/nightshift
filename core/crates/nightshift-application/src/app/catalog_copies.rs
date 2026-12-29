//! What projects keep of the catalogs that one set for every project makes unneeded, for the
//! catalogs page and for the migration of one project, and taking it out of them.

use std::path::{Path, PathBuf};

use nightshift_domain::catalog_copies::Fate;
use serde_json::{json, Value};

use crate::planning::label_pages;
use crate::project::site::Site;
use crate::rules::catalog::copies::{self, Leftover, What};
use crate::system::fs;

use super::catalogs::CatalogsError;
use super::contract::value;
use super::plans::IN_THE_APP;
use super::{plugin, projects, records};

const PREFIX: &str = "ns ui";

fn fate(fate: Fate) -> &'static str {
    value(
        "COPY_FATES",
        match fate {
            Fate::Shared => "shared",
            Fate::Gathered => "gathered",
            Fate::Own => "own",
        },
    )
}

/// One thing the project `id` keeps, as a `CatalogCopy`.
pub(super) fn copy_json(id: &str, one: &Leftover) -> Value {
    let (kind, title, location) = match &one.what {
        What::Entry { title, file, .. } => (
            "entry",
            title.clone(),
            Some(records::relative(&one.project, file)),
        ),
        What::Folders { paths, .. } => ("folders", paths.join("\n"), None),
        What::Template { file, .. } => ("template", file.clone(), None),
    };
    json!({
        "projectId": id,
        "id": one.id(),
        "catalog": one.catalog,
        "kind": value("COPY_KINDS", kind),
        "title": title,
        "location": location,
        "fate": fate(one.fate),
        "forTeam": one.for_team,
    })
}

/// The projects a shift can start in, each with its id under its folder.
fn ready() -> Result<Vec<(PathBuf, String)>, CatalogsError> {
    let (_, all) = projects::list().map_err(CatalogsError::Unreadable)?;
    Ok(all
        .into_iter()
        .filter(|p| p.state == projects::State::Ready)
        .map(|p| (fs::resolved_or_same(Path::new(&p.path)), p.id))
        .collect())
}

fn id_of<'a>(ready: &'a [(PathBuf, String)], project: &Path) -> Option<&'a str> {
    let own = fs::resolved_or_same(project);
    ready
        .iter()
        .find(|(path, _)| *path == own)
        .map(|(_, id)| id.as_str())
}

fn sites() -> Result<Vec<Site>, CatalogsError> {
    copies::sites(None).map_err(CatalogsError::Unreadable)
}

/// What every ready project keeps of the catalogs: a `CatalogCopiesResponse`.
///
/// # Errors
/// No plugin copy is installed, or the projects or an entry cannot be read.
pub fn all() -> Result<Value, CatalogsError> {
    let root = plugin::found().map_err(CatalogsError::NoCopy)?.root;
    let held = copies::leftovers(&root, &sites()?).map_err(CatalogsError::Unreadable)?;
    let ready = ready()?;
    let listed: Vec<Value> = held
        .iter()
        .filter_map(|one| Some(copy_json(id_of(&ready, &one.project)?, one)))
        .collect();
    Ok(json!({ "copies": listed }))
}

/// Takes the copies a `CatalogCopiesChoice` names out of their projects, and answers as [`all`] does
/// then.
///
/// # Errors
/// The request is not one, or something cannot be read, written or removed.
pub fn remove(body: &Value) -> Result<Value, CatalogsError> {
    let invalid = || CatalogsError::Invalid("the choice names each copy by project and id".into());
    let chosen = body
        .get("copies")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let (root, ready) = (
        plugin::found().map_err(CatalogsError::NoCopy)?.root,
        ready()?,
    );
    let sites = sites()?;
    let chosen = chosen
        .iter()
        .map(|one| {
            let text = |field: &str| one.get(field).and_then(Value::as_str);
            let (project, id) = (text("projectId")?, text("id")?);
            let site = sites
                .iter()
                .find(|s| id_of(&ready, s.workspace()) == Some(project))?;
            Some((site.workspace().to_path_buf(), id.to_owned()))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(invalid)?;
    let went =
        copies::settle(&root, &sites, &chosen, IN_THE_APP).map_err(CatalogsError::Unreadable)?;
    for one in went.iter().filter(|l| l.fate == Fate::Gathered) {
        label_pages::redraw(PREFIX, &one.catalog, None, true);
    }
    all()
}
