//! The findings a project has open, from the snag log of every shift still live and the project's
//! own. Each stays in its log: closing one writes its disposition there, and one kept for later
//! becomes a draft that its bullet links.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use nightshift_domain::draft::Draft;
use nightshift_domain::finding::{self, Finding};
use nightshift_domain::{decision, fits, punch};

use crate::planning::drafts::{self, Kept};
use crate::project::paths::relative;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::record_files;
use crate::record::shared_text;
use crate::record::trail;
use crate::system::clock::today;
use crate::system::write;

/// A draft or an item named by its id: "draft nqcw", "item id kw5b".
static NAMED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(draft|item)(?: id)? ([a-z][a-z0-9]{3})\b").expect("compiles"));

/// An open finding with its log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub finding: Finding,
    /// The shift whose log holds it; empty for the project's own log.
    pub shift: String,
    pub file: PathBuf,
    /// The id and the title of the item it names, when the shift's list has it.
    pub item: Option<(String, String)>,
}

/// Each live snag log with the shift it belongs to, the project's own last.
fn logs(site: &Site) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = crate::shift::shifts::names(site)
        .into_iter()
        .filter_map(|run| {
            let file = site.for_shift(&run).path("snag-log")?;
            Some((run, file))
        })
        .collect();
    // A workspace that keeps one shift has one log, and one with runs a log of its own besides.
    let own = site
        .path("project-snag-log")
        .or_else(|| site.path("snag-log").filter(|_| out.is_empty()));
    out.extend(own.map(|f| (String::new(), f)));
    out.retain(|(_, file)| is_plain_file(file));
    out
}

/// The item numbered `number` in the shift's list: its id and title.
fn item_of(site: &Site, run: &str, number: usize) -> Option<(String, String)> {
    let list = crate::shift::punch_file::read(&site.for_shift(run).path("punch-list")?).ok()?;
    let items = punch::items(&list);
    let item = items
        .iter()
        .find(|i| punch::item_number(&i.label).parse() == Ok(number))
        .or_else(|| items.get(number.checked_sub(1)?))?;
    Some((item.id.clone(), item.label.clone()))
}

/// Every finding still open, run by run.
///
/// # Errors
/// A log could not be read.
pub fn open(site: &Site) -> Result<Vec<Found>, String> {
    let mut out = Vec::new();
    for (run, file) in logs(site) {
        // A log with a damaged byte shows its findings all the same; closing one refuses to write it.
        let Some(text) =
            record_files::text(&file).map_err(|e| format!("reading {}: {e}", file.display()))?
        else {
            continue;
        };
        for finding in finding::open(&run, &text) {
            out.push(Found {
                item: finding
                    .item
                    .filter(|_| !run.is_empty())
                    .and_then(|number| item_of(site, &run, number)),
                finding,
                shift: run.clone(),
                file: file.clone(),
            });
        }
    }
    Ok(out)
}

/// The text of a log for a change to start from.
fn to_change(file: &Path) -> Result<String, String> {
    write::text_to_change(file).map_err(|e| format!("reading {}: {e}", file.display()))
}

/// Write `said` and today's day at the end of the finding's bullet. The caller holds the site lock.
fn write_end(site: &Site, found: &Found, said: &str) -> Result<(), String> {
    let file = &found.file;
    let shown = file.display();
    let text = to_change(file)?;
    let said = shared_text::kept(site, file, said);
    let said = format!("{said}{}{}", decision::SEPARATOR, today());
    let next = finding::closed(&found.shift, &text, &found.finding.id, &said)
        .ok_or_else(|| format!("no open finding {}", found.finding.id))?;
    write::replace(file, &next).map_err(|e| format!("writing {shown}: {e}"))
}

/// Where the draft or the item of a waiting plan or a live shift with this id is.
fn place_of(site: &Site, id: &str) -> Option<String> {
    if let Some(kept) = drafts::all(site).into_iter().find(|k| k.draft.id == id) {
        return Some(kept.file.display().to_string());
    }
    let plans = crate::planning::plans::waiting(site)
        .into_iter()
        .map(|w| w.list(site));
    let shifts = crate::shift::shifts::names(site)
        .into_iter()
        .filter_map(|run| site.for_shift(&run).path("punch-list"));
    plans
        .chain(shifts)
        .find(|list| {
            crate::shift::punch_file::read(list)
                .is_ok_and(|text| punch::items(&text).iter().any(|i| i.id == id))
        })
        .map(|list| crate::shift::punch_file::item_place(&list, id))
}

/// `why`, read in the folder `here`, with each draft and plan item it names by id linked.
fn linked(site: &Site, why: &str, here: &Path) -> String {
    NAMED
        .replace_all(why, |found: &regex::Captures| {
            let (kind, id) = (&found[1], &found[2]);
            place_of(site, id).map_or_else(
                || found[0].to_owned(),
                |to| {
                    format!(
                        "[{kind} {id}]({})",
                        relative(&here.display().to_string(), &to)
                    )
                },
            )
        })
        .into_owned()
}

/// Close the finding `id` with one of the log's dispositions and why.
///
/// # Errors
/// No open finding has that id, the lock is busy, or the log could not be written.
pub fn close(site: &Site, id: &str, disposition: &str, why: &str) -> Result<(), String> {
    let _held = drafts::hold(site)?;
    let found = named(site, id)?;
    let why = &linked(
        site,
        why,
        found.file.parent().unwrap_or_else(|| Path::new("")),
    );
    write_end(site, &found, &finding::disposed(disposition, why))
}

/// The open finding `id` names.
///
/// # Errors
/// A log could not be read, or no open finding has that id; the refusal names those there are.
pub fn named(site: &Site, id: &str) -> Result<Found, String> {
    let open = open(site)?;
    if let Some(found) = open.iter().find(|f| f.finding.id == id) {
        return Ok(found.clone());
    }
    let titled = |f: &Found| fits::titled(&f.finding.id, &f.finding.title);
    Err(fits::FINDING.refusal(id, open.iter().map(titled)))
}

/// What a draft's `from` calls the finding it came from.
fn origin(id: &str) -> String {
    format!("finding {id}")
}

/// The disposition of a finding kept for later as the draft `kept`, which it links.
fn kept_as(found: &Found, kept: &Kept) -> String {
    let here = found.file.parent().unwrap_or_else(|| Path::new(""));
    let to = relative(
        &here.display().to_string(),
        &kept.file.display().to_string(),
    );
    format!(
        "answered: kept for later as the draft [{}]({to})",
        kept.draft.title
    )
}

/// Keep the finding `id` for later as a draft, linked both ways. Asked twice, there is one draft.
///
/// # Errors
/// No finding has that id, the lock is busy, or a file could not be written.
pub fn to_draft(site: &Site, id: &str) -> Result<Kept, String> {
    let folder = drafts::folder(site).ok_or("this workspace keeps no drafts")?;
    let _held = drafts::hold(site)?;
    let mark = format!("{}]", origin(id));
    let before = drafts::all(site)
        .into_iter()
        .find(|k| k.draft.from.contains(&mark));
    let found = match (named(site, id), before) {
        (Err(_), Some(kept)) => return Ok(kept),
        (Ok(found), Some(kept)) => {
            // Its draft was written and its bullet was not.
            write_end(site, &found, &kept_as(&found, &kept))?;
            return Ok(kept);
        }
        (found, None) => found?,
    };
    // A log that cannot be written leaves no draft behind.
    to_change(&found.file)?;
    let shown = |p: &Path| p.display().to_string();
    let here = found.file.parent().unwrap_or_else(|| Path::new(""));
    let log = if found.shift.is_empty() {
        "Snag log".to_owned()
    } else {
        format!("Snag log of {}", found.shift)
    };
    let (title, rest) = decision::headline(&found.finding.title, &found.finding.evidence);
    let kept = drafts::add(
        site,
        &Draft {
            title,
            body: trail::moved(site, &rest, here, &folder),
            from: format!(
                "[{log}, {}]({})",
                origin(id),
                relative(&shown(&folder), &shown(&found.file))
            ),
            ..Draft::default()
        },
    )?;
    write_end(site, &found, &kept_as(&found, &kept))?;
    drafts::build_held(site)?;
    Ok(kept)
}
