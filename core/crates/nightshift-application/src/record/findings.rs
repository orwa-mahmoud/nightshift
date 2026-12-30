//! The findings a project has open, from the snags of every shift still live and the project's own.
//! Each stays where it is: closing one writes how in its file, and one kept for later becomes a draft
//! that it links.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use nightshift_domain::draft::Draft;
use nightshift_domain::finding::{self, Finding};
use nightshift_domain::snag::Snag;
use nightshift_domain::{decision, fits, punch};

use crate::planning::drafts::{self, Kept};
use crate::project::paths::relative;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::record::decisions;
use crate::record::snags;
use crate::record::trail;
use crate::system::clock::{local_now, today, Precision};

/// A draft or an item named by its id: "draft nqcw", "item id kw5b".
static NAMED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(draft|item)(?: id)? ([a-z][a-z0-9]{3})\b").expect("compiles"));

/// An open finding with its log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub finding: Finding,
    /// The shift whose log holds it; empty for the project's own log.
    pub shift: String,
    /// The file that holds its words: its own, or the log it is typed into.
    pub file: PathBuf,
    pub log: PathBuf,
    /// The id it had as a bullet of the log, before it got a file.
    pub before: String,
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
    out.retain(|(_, file)| is_plain_file(file) || is_plain_folder(&snags::folder(file)));
    out
}

/// The item of the shift's list that a finding was found on, by its name `called` or by its number: its
/// id and title.
fn item_of(
    site: &Site,
    run: &str,
    called: &str,
    number: Option<usize>,
) -> Option<(String, String)> {
    if run.is_empty() || (called.is_empty() && number.is_none()) {
        return None;
    }
    let list = crate::shift::punch_file::read(&site.for_shift(run).path("punch-list")?).ok()?;
    let items = punch::items(&list);
    let item = items
        .iter()
        .find(|item| decisions::item_words(&item.label) == called)
        .or_else(|| punch::numbered(&items, number?))?;
    Some((item.id.clone(), item.label.clone()))
}

/// Every finding still open, run by run.
///
/// # Errors
/// A log could not be read.
pub fn open(site: &Site) -> Result<Vec<Found>, String> {
    let mut out = Vec::new();
    for (run, file) in logs(site) {
        // A record with a damaged byte shows its findings all the same; closing one refuses to write it.
        let logged =
            snags::logged(&run, &file).map_err(|e| format!("reading {}: {e}", file.display()))?;
        for one in logged {
            if one.finding.disposition.is_some() {
                continue;
            }
            let finding = one.finding.finding;
            out.push(Found {
                item: item_of(site, &run, &one.item, finding.item),
                finding,
                shift: run.clone(),
                file: one.file,
                log: file.clone(),
                before: one.before,
            });
        }
    }
    Ok(out)
}

/// The site of the shift whose log holds the finding, or `site` for the project's own.
fn site_of(site: &Site, found: &Found) -> Site {
    if found.shift.is_empty() {
        site.clone()
    } else {
        site.for_shift(&found.shift)
    }
}

/// The finding in a file of its own, which a bullet gets first. The caller holds the site lock.
fn in_own_file(site: &Site, mut found: Found) -> Result<Found, String> {
    if !snags::is_own_file(&found.file) {
        let of = (found.shift.as_str(), found.finding.id.as_str());
        found.file = snags::give_file(&site_of(site, &found), &found.log, of)?;
    }
    Ok(found)
}

/// Settle the finding in its file: `said`, with today's day. The caller holds the site lock.
fn settle(site: &Site, found: &Found, said: &str) -> Result<(), String> {
    let site = site_of(site, found);
    snags::settle(&site, &found.file, said, &today())?;
    if let Err(why) = snags::draw_held(&site, &found.log) {
        eprintln!("ns: {} was not drawn again: {why}", found.log.display());
    }
    Ok(())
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

/// Add what was `found` with its evidence as a snag of the shift `in_hand`, or of the project of `site`
/// with none: its id and its file. `item` names the item it was found on, by id or number, and `done` says how it
/// was settled already.
///
/// # Errors
/// The shift has no such item, the lock is busy, or the snag could not be written.
pub fn add(
    site: &Site,
    in_hand: Option<&Site>,
    (found, evidence): (&str, &str),
    item: &str,
    done: Option<&str>,
) -> Result<(String, PathBuf), String> {
    let mut snag = Snag::found(found, evidence);
    if !item.is_empty() {
        let shift = in_hand.ok_or("an item is named only for a snag of a shift")?;
        snag.item = decisions::item_called(shift, item)?;
    }
    snag.created = local_now(Precision::Minute);
    if let Some(done) = done {
        let here = snags::log_of(site, in_hand).map_or_default(|log| snags::folder(&log));
        snag.settle(&linked(site, done, &here), &today());
    }
    let file = snags::add(site, in_hand, snag)?;
    let id = file
        .file_name()
        .and_then(|name| decision::file_id(&name.to_string_lossy()))
        .unwrap_or_default();
    Ok((id, file))
}

/// Close the finding `id` with one of the log's dispositions and why.
///
/// # Errors
/// No open finding has that id, the lock is busy, or the log could not be written.
pub fn close(site: &Site, id: &str, disposition: &str, why: &str) -> Result<(), String> {
    let _held = drafts::hold(site)?;
    let found = in_own_file(site, named(site, id)?)?;
    let why = &linked(
        site,
        why,
        found.file.parent().unwrap_or_else(|| Path::new("")),
    );
    settle(site, &found, &finding::disposed(disposition, why))
}

/// The open finding `id` names.
///
/// # Errors
/// A log could not be read, or no open finding has that id; the refusal names those there are.
pub fn named(site: &Site, id: &str) -> Result<Found, String> {
    let open = open(site)?;
    let is_named = |f: &&Found| f.finding.id == id || (!id.is_empty() && f.before == id);
    if let Some(found) = open.iter().find(is_named) {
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
            // Its draft was written and its own file was not.
            let found = in_own_file(site, found)?;
            settle(site, &found, &kept_as(&found, &kept))?;
            return Ok(kept);
        }
        // A log that cannot be written leaves no draft behind.
        (found, None) => in_own_file(site, found?)?,
    };
    let shown = |p: &Path| p.display().to_string();
    let here = found.file.parent().unwrap_or_else(|| Path::new(""));
    let log = if found.shift.is_empty() {
        "Snags".to_owned()
    } else {
        format!("Snags of {}", found.shift)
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
    settle(site, &found, &kept_as(&found, &kept))?;
    drafts::build_held(site)?;
    Ok(kept)
}
