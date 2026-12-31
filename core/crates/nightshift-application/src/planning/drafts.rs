//! Known work for a later shift, one file per draft in `staging/drafts/`. The drafting table is the
//! page built from them: a box or a bullet typed below its rule becomes a file, and anything else
//! there stays as it was written.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use nightshift_domain::draft::{circle, Draft, Kind, State};
use nightshift_domain::inbox::{read, Piece};
use nightshift_domain::table_cells::cell;
use nightshift_domain::{fits, nav, plan, punch};

use crate::project::paths::relative;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::record::ids;
use crate::record::named_files;
use crate::record::record_files;
use crate::record::shared_text;
use crate::record::trail;
use crate::rules::labels::{Labels, PRIORITIES, TAGS};
use crate::system::clock::{epoch_now, local_time, Precision};
use crate::system::lock::{PidLock, LONG_WAIT};
use crate::system::write;

/// What the drafting table opens with.
const HEAD: &str = "Known work for a later shift, one file each. Change a draft in its own file, in the app, or with\n`ns draft`. Below the line, a box (`- [ ]`) becomes a draft and a bullet (`- `) becomes an idea.";

/// The lines the drafting table's template has held, so that what a person wrote above its rule
/// is told apart and kept.
const TEMPLATE_LINES: &str = include_str!("template-lines-before-drafts.txt");

/// A draft with its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub draft: Draft,
    pub file: PathBuf,
}

fn io(what: &str, path: &Path, e: &std::io::Error) -> String {
    format!("{what} {} failed: {e}", path.display())
}

/// The folder the drafts are in; `None` for a workspace that keeps them in its drafting table.
#[must_use]
pub fn folder(site: &Site) -> Option<PathBuf> {
    site.path("drafts")
}

/// Every draft, whatever became of it, in name order, damaged characters replaced. A file that is
/// no draft is passed over.
#[must_use]
pub fn all(site: &Site) -> Vec<Kept> {
    folder(site).map_or_default(|dir| {
        named_files::files(&dir)
            .into_iter()
            .filter_map(|file| {
                let name = file.file_name()?.to_string_lossy().into_owned();
                let draft = Draft::read(&name, &record_files::shown(&file))?;
                Some(Kept { draft, file })
            })
            .collect()
    })
}

/// The drafts and the ideas still open, each group most urgent first, then in the order they were
/// written down.
#[must_use]
pub fn open(site: &Site) -> Vec<Kept> {
    let priorities = Labels::of(Some(site), PRIORITIES);
    let mut open: Vec<Kept> = all(site)
        .into_iter()
        .filter(|k| k.draft.state == State::Open)
        .collect();
    open.sort_by_key(|k| {
        (
            k.draft.kind == Kind::Idea,
            priorities.rank(&k.draft.priority),
            k.draft.created.clone(),
        )
    });
    open
}

/// How much waits: the drafts a plan could take, and the ideas. What is still typed in the table
/// counts with them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Waiting {
    pub drafts: usize,
    pub ideas: usize,
}

#[must_use]
pub fn waiting(site: &Site) -> Waiting {
    let typed = table(site)
        .and_then(|t| fs::read_to_string(t).ok())
        .unwrap_or_default();
    let mut out = Waiting {
        drafts: punch::open_drafts(&typed),
        ideas: 0,
    };
    for kept in all(site) {
        if kept.draft.state == State::Open {
            match kept.draft.kind {
                Kind::Draft => out.drafts += 1,
                Kind::Idea => out.ideas += 1,
            }
        }
    }
    out
}

fn table(site: &Site) -> Option<PathBuf> {
    site.path("drafting-table").filter(|t| is_plain_file(t))
}

/// Hold the site lock while drafts change.
///
/// # Errors
/// Something else holds it.
pub fn hold(site: &Site) -> Result<PidLock, String> {
    hold_for(site, LONG_WAIT)
}

/// The same for as many `tries` as the caller can wait.
///
/// # Errors
/// Something else still holds it.
pub fn hold_for(site: &Site, tries: u32) -> Result<PidLock, String> {
    site.hold(tries).ok_or_else(|| {
        "another command is still writing this project's records; run this again once it has ended"
            .to_owned()
    })
}

/// Write `draft` as a new file: the caller holds the site lock.
///
/// # Errors
/// The workspace keeps no drafts folder, or the file could not be written.
pub fn add(site: &Site, draft: &Draft) -> Result<Kept, String> {
    add_at(site, draft, epoch_now())
}

fn add_at(site: &Site, draft: &Draft, at: i64) -> Result<Kept, String> {
    let dir = folder(site).ok_or(
        "this workspace keeps its drafts in the drafting table; ns migrate-state --apply moves it to a layout with draft files",
    )?;
    fs::create_dir_all(&dir).map_err(|e| io("creating", &dir, &e))?;
    if !is_plain_folder(&dir) {
        return Err(format!("{} is not a folder", dir.display()));
    }
    let mut draft = draft.clone();
    draft.title = told(site, &draft.title);
    draft.body = told(site, &draft.body);
    keyed(site, &mut draft);
    if draft.created.is_empty() {
        draft.created = local_time(at, Precision::Second).unwrap_or_default();
    }
    let file = named_files::new_file(site, &dir, &draft.title)?;
    draft.id = nightshift_domain::decision::file_id(&file.to_string_lossy()).unwrap_or_default();
    write::replace(&file, &draft.text()).map_err(|e| io("writing", &file, &e))?;
    Ok(Kept { draft, file })
}

/// `text` as the site's draft files hold it.
#[must_use]
pub fn told(site: &Site, text: &str) -> String {
    folder(site).map_or_else(
        || text.to_owned(),
        |dir| shared_text::kept(site, &dir.join("draft.md"), text),
    )
}

/// Put the catalogs' keys where a draft names a label by the name people read.
fn keyed(site: &Site, draft: &mut Draft) {
    if !draft.priority.is_empty() {
        if let Some(key) = Labels::of(Some(site), PRIORITIES).key_of(&draft.priority) {
            key.clone_into(&mut draft.priority);
        }
    }
    if !draft.tags.is_empty() {
        let labels = Labels::of(Some(site), TAGS);
        for tag in &mut draft.tags {
            if let Some(key) = labels.key_of(tag) {
                key.clone_into(tag);
            }
        }
    }
}

/// Whether the record of `kept` can be written again. One read past a damaged byte cannot: what
/// stood there would be lost.
fn can_change(kept: &Kept) -> Result<(), String> {
    write::text_to_change(&kept.file)
        .map(drop)
        .map_err(|e| io("reading", &kept.file, &e))
}

/// Write a draft's changed record back to its file. The caller holds the site lock.
///
/// # Errors
/// The file could not be written.
pub fn save(kept: &Kept) -> Result<(), String> {
    can_change(kept)?;
    write::replace(&kept.file, &kept.draft.text()).map_err(|e| io("writing", &kept.file, &e))
}

/// The draft `id`.
#[must_use]
pub fn find(site: &Site, id: &str) -> Option<Kept> {
    all(site).into_iter().find(|k| k.draft.id == id)
}

/// The draft called `id`.
///
/// # Errors
/// There is none, in words that name the drafts there are.
pub fn named(site: &Site, id: &str) -> Result<Kept, String> {
    find(site, id).ok_or_else(|| no_draft(&all(site), id))
}

/// That none of `all` is the draft `said`, and the ones there are: those that wait first.
fn no_draft(all: &[Kept], said: &str) -> String {
    let (waiting, closed): (Vec<&Kept>, Vec<&Kept>) =
        all.iter().partition(|k| k.draft.state == State::Open);
    let titled = |k: &Kept| fits::titled(&k.draft.id, &k.draft.title);
    fits::DRAFT.refusal(said, waiting.into_iter().chain(closed).map(titled))
}

/// Check what `id` would wait for: every id is a draft, or one `id` waits for already, and none of
/// them waits for `id` in turn.
///
/// # Errors
/// An id that is no draft, or the ids that would wait for each other.
pub fn check_after(site: &Site, id: &str, after: &[String]) -> Result<(), String> {
    let all = all(site);
    let waits = |one: &str| {
        all.iter()
            .find(|k| k.draft.id == one)
            .map_or_default(|k| k.draft.after.clone())
    };
    let carried = waits(id);
    if let Some(unknown) = after
        .iter()
        .find(|a| !carried.contains(a) && !all.iter().any(|k| k.draft.id == **a))
    {
        return Err(no_draft(&all, unknown));
    }
    match circle(id, after, &waits) {
        Some(path) => Err(format!(
            "these drafts would wait for each other: {}",
            path.join(" → ")
        )),
        None => Ok(()),
    }
}

/// Put a draft into the plan called `name`, starting that plan when it is not there: its lines
/// become an item, linked both ways. The caller holds the site lock. Gives the item's id and the
/// plan's file.
///
/// # Errors
/// The plan cannot be started or written, or the draft's record cannot.
pub fn plan_it(site: &Site, kept: &mut Kept, name: &str) -> Result<(String, PathBuf), String> {
    can_change(kept)?;
    let started = crate::planning::plans::start_named(site, name)
        .map_err(|why| format!("plan {name} cannot take the item: {why}"))?;
    let file = started.file().to_path_buf();
    let id = put_in(site, kept, &file, name)?;
    Ok((id, file))
}

/// What an item's line that links the draft it was made from opens with.
const DRAFT_LINE: &str = "Draft: ";

/// Put a draft into the list of items at `file`, which people call `name`, as [`plan_it`] does.
///
/// # Errors
/// The list or the draft's record cannot be written.
pub fn put_in(site: &Site, kept: &mut Kept, file: &Path, name: &str) -> Result<String, String> {
    can_change(kept)?;
    let text = crate::shift::punch_file::read(file).map_err(|e| io("reading", file, &e))?;
    let id = ids::fresh(site, &punch::item_ids(&text)).ok_or("no free item id; run this again")?;
    let dir = |p: &Path| p.parent().map_or_default(|d| d.display().to_string());
    let link = |from: &Path, to: &Path| relative(&dir(from), &to.display().to_string());
    let priorities = Labels::of(Some(site), PRIORITIES);
    let mut lines = Vec::new();
    if !kept.draft.priority.is_empty() {
        lines.push(format!(
            "Priority: {}",
            priorities.name(&kept.draft.priority)
        ));
    }
    lines.push(format!(
        "{DRAFT_LINE}[{}]({})",
        kept.draft.id,
        link(file, &kept.file)
    ));
    let mut item = kept.draft.clone();
    if let (Some(from), Some(to)) = (kept.file.parent(), file.parent()) {
        item.body = trail::moved(site, &item.body, from, to);
    }
    let item = shared_text::kept(site, file, &item.item(&id, &lines));
    let next = plan::insert_items(&text, &item);
    crate::shift::punch_file::change(file, &text, &next).map_err(|e| io("writing", file, &e))?;
    taken(kept, file, name, &id)?;
    Ok(id)
}

/// Close a draft whose item `id` the list at `file`, which people call `name`, holds now.
///
/// # Errors
/// The draft's record cannot be written.
pub fn taken(kept: &mut Kept, file: &Path, name: &str, id: &str) -> Result<(), String> {
    let dir = kept
        .file
        .parent()
        .map_or_default(|d| d.display().to_string());
    let link = relative(&dir, &crate::shift::punch_file::item_place(file, id));
    kept.draft.state = State::Planned;
    kept.draft.plan = format!("[{name}]({link})");
    save(kept)
}

/// What a closed draft's record says of it: when it was closed, and why when a `reason` is given.
#[must_use]
pub fn closed_at(now: &str, reason: &str) -> String {
    if reason.is_empty() {
        now.to_owned()
    } else {
        format!("{now} — {reason}")
    }
}

/// The item `id` was moved to the list at `file`, which people call `name`: the draft it was made
/// from says so.
///
/// # Errors
/// The draft's record cannot be written.
pub fn item_moved(site: &Site, id: &str, file: &Path, name: &str) -> Result<(), String> {
    match made_into(site, id) {
        Some(mut kept) => taken(&mut kept, file, name, id),
        None => Ok(()),
    }
}

/// The draft the item `id` was made from.
fn made_into(site: &Site, id: &str) -> Option<Kept> {
    all(site)
        .into_iter()
        .find(|k| k.draft.taken_by().is_some_and(|(_, _, item)| item == id))
}

/// Keep the item `id` of a list that goes away as a draft: the one it was made from is open again,
/// with the words `item` gives it now, or else `item` becomes a new one. The caller holds the site
/// lock.
///
/// # Errors
/// The draft could not be written.
pub fn give_back(site: &Site, id: &str, item: &Draft) -> Result<Kept, String> {
    let Some(mut kept) = made_into(site, id) else {
        return add(site, item);
    };
    let own = format!("- {DRAFT_LINE}[{}](", kept.draft.id);
    let body: Vec<&str> = item.body.lines().filter(|l| !l.starts_with(&own)).collect();
    kept.draft.title = told(site, &item.title);
    kept.draft.body = told(site, body.join("\n").trim_matches('\n'));
    kept.draft.state = State::Open;
    kept.draft.plan.clear();
    save(&kept)?;
    Ok(kept)
}

/// The name of the list that took `kept`, as the list itself gives it, while its item there is
/// still open.
///
/// # Errors
/// The list is there and cannot be read.
pub fn held_by(kept: &Kept) -> Result<Option<String>, String> {
    let (Some((name, file, id)), Some(folder)) = (kept.draft.taken_by(), kept.file.parent()) else {
        return Ok(None);
    };
    let list = crate::shift::punch_file::list_of(&folder.join(file));
    let text = match crate::shift::punch_file::read(&list) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io("reading", &list, &e)),
    };
    let open = punch::items(&text)
        .iter()
        .enumerate()
        .any(|(nth, i)| i.id == id && punch::item_is_open_work(&text, nth, i));
    let now = punch::shift_name(&text);
    Ok(open.then(|| if now.is_empty() { name.to_owned() } else { now }))
}

/// What is left of the table once its entries are files: each line as written, without the blank
/// lines that parted them and without its placeholder.
fn left_of(pieces: &[String]) -> String {
    let mut out = String::new();
    let mut gap = false;
    for piece in pieces {
        for line in piece.lines() {
            if line.trim().is_empty() {
                gap = true;
                continue;
            }
            if line.starts_with("(empty") {
                continue;
            }
            if gap && !out.is_empty() {
                out.push('\n');
            }
            gap = false;
            out.push_str(line);
            out.push('\n');
        }
        gap = true;
    }
    out
}

/// What the table holds: the entries that become files, and every other line a person wrote.
fn typed(text: &str) -> (Vec<Draft>, String) {
    let inbox = read(text);
    let rule = inbox.rule;
    let lines: Vec<&str> = text.lines().collect();
    let mut entries = Vec::new();
    let mut left = Vec::new();
    if let Some(rule) = rule {
        let known: Vec<&str> = TEMPLATE_LINES.lines().chain(HEAD.lines()).collect();
        let own: Vec<&str> = lines[..rule - 1]
            .iter()
            .map(|l| l.trim_end())
            .filter(|l| !known.contains(l) && !built(l))
            .collect();
        left.push(own.join("\n"));
    }
    let from = rule.unwrap_or(0);
    let mut at = 0;
    let mut kept = String::new();
    for piece in &inbox.pieces {
        let (start, count, entry) = match piece {
            Piece::Kept(line) => (at + 1, 1, line.as_str()),
            Piece::Entry { start, text } => (*start, text.split('\n').count(), text.as_str()),
        };
        at = start + count - 1;
        if start <= from {
            continue;
        }
        if let Piece::Entry { .. } = piece {
            if let Some(draft) = Draft::of_entry(entry) {
                entries.push(draft);
                continue;
            }
        }
        // A rule parted the sections of the old page; the built one has a single rule.
        if entry.trim_end() != "---" {
            kept.push_str(entry);
            kept.push('\n');
        }
    }
    left.push(kept);
    (entries, left_of(&left))
}

/// Whether a line above the rule is one the page itself writes.
fn built(line: &str) -> bool {
    line.starts_with('|') || matches!(line, "# Drafting table" | "## Ideas" | "---")
}

/// Write every box and bullet typed below the table's rule as its own file, in the order they
/// stand. The caller holds the site lock. Gives the text that stays in the table.
///
/// # Errors
/// The table is there and cannot be read, or a file could not be written.
pub fn import(site: &Site) -> Result<String, String> {
    let Some(file) = table(site).filter(|t| t.holds_file()) else {
        return Ok(String::new());
    };
    let text = fs::read_to_string(&file).map_err(|e| io("reading", &file, &e))?;
    let (entries, left) = typed(&nav::without(&text));
    let now = epoch_now();
    let table_folder = table(site).and_then(|t| t.parent().map(Path::to_path_buf));
    for (mut draft, n) in entries.into_iter().zip(0..) {
        if let (Some(from), Some(to)) = (&table_folder, folder(site)) {
            draft.body = trail::moved(site, &draft.body, from, &to);
        }
        // The same entry again, after a pass that stopped before the page was written.
        let again = all(site)
            .iter()
            .any(|k| k.draft.title == draft.title && k.draft.body == draft.body);
        if !again {
            // A second apart, so the list keeps the order the table gave them.
            add_at(site, &draft, now + n)?;
        }
    }
    Ok(left)
}

/// The page's rows for `drafts`, with a column for what one of them carries: a priority, tags, or
/// something it waits for.
fn rows(
    first: &str,
    drafts: &[&Kept],
    page: &Path,
    every: &[Kept],
    labels: &(Labels, Labels),
) -> String {
    let dir = page.parent().map_or_default(|d| d.display().to_string());
    let link = |k: &Kept| {
        format!(
            "[{}]({})",
            cell(&k.draft.title),
            relative(&dir, &k.file.display().to_string()).replace(' ', "%20")
        )
    };
    let mut columns: Vec<(&str, Vec<String>)> =
        vec![(first, drafts.iter().map(|k| link(k)).collect())];
    let mut optional = |name, cells: Vec<String>| {
        if cells.iter().any(|c| !c.is_empty()) {
            columns.push((name, cells));
        }
    };
    optional(
        "Priority",
        drafts
            .iter()
            .map(|k| cell(labels.0.name(&k.draft.priority)))
            .collect(),
    );
    optional(
        "Tags",
        drafts
            .iter()
            .map(|k| {
                let names: Vec<&str> = k.draft.tags.iter().map(|t| labels.1.name(t)).collect();
                cell(&names.join(", "))
            })
            .collect(),
    );
    optional(
        "After",
        drafts
            .iter()
            .map(|k| {
                let waits: Vec<String> = k
                    .draft
                    .after
                    .iter()
                    .filter_map(|a| every.iter().find(|o| o.draft.id == *a))
                    .filter(|o| o.draft.state == State::Open)
                    .map(link)
                    .collect();
                waits.join(", ")
            })
            .collect(),
    );
    columns.push((
        "Date",
        drafts
            .iter()
            .map(|k| k.draft.created.chars().take(10).collect())
            .collect(),
    ));
    let names: Vec<&str> = columns.iter().map(|(n, _)| *n).collect();
    let mut out = format!(
        "| {} |\n|{}\n",
        names.join(" | "),
        " --- |".repeat(names.len())
    );
    for row in 0..drafts.len() {
        let cells: Vec<&str> = columns.iter().map(|(_, c)| c[row].as_str()).collect();
        out.extend(["| ", &cells.join(" | "), " |\n"]);
    }
    out
}

/// Build the drafting table from the draft files, after writing a file for each entry typed in it.
/// Nothing for a workspace that keeps no draft files, or no table and no draft.
///
/// # Errors
/// The lock is busy, or a file could not be written.
pub fn build(site: &Site) -> Result<(), String> {
    let _held = hold(site)?;
    build_held(site)
}

/// Whether the drafting table `text` holds anything somebody typed, an entry or a line of their own,
/// beside the drafts it lists.
#[must_use]
pub fn has_typed(text: &str) -> bool {
    let (entries, left) = typed(&nav::without(text));
    !entries.is_empty() || !left.trim().is_empty()
}

/// Give what a person typed in the table its files, so that whoever lists the drafts sees it too.
/// Nothing is written when nothing was typed. The caller does not hold the site lock.
///
/// # Errors
/// The lock is busy, or a file could not be written.
pub fn settle(site: &Site) -> Result<(), String> {
    let waits = folder(site).is_some()
        && table(site)
            .and_then(|t| fs::read_to_string(t).ok())
            .is_some_and(|text| !typed(&nav::without(&text)).0.is_empty());
    if waits {
        build(site)
    } else {
        Ok(())
    }
}

/// As [`build`], for a caller that holds the site lock.
///
/// # Errors
/// A file could not be written.
pub fn build_held(site: &Site) -> Result<(), String> {
    page_held(site)?;
    trail::refresh_held(site, &[])
}

/// The open drafts and ideas in the order their page lists them.
#[must_use]
pub fn listed(site: &Site) -> Vec<Kept> {
    let (mut drafts, ideas): (Vec<Kept>, Vec<Kept>) = open(site)
        .into_iter()
        .partition(|k| k.draft.kind == Kind::Draft);
    drafts.extend(ideas);
    drafts
}

/// The page alone, as [`build_held`] writes it before the records' links.
///
/// # Errors
/// A file could not be written.
pub fn page_held(site: &Site) -> Result<(), String> {
    let (Some(_), Some(page)) = (folder(site), site.path("drafting-table")) else {
        return Ok(());
    };
    let is_link = page.is_link();
    if is_link {
        return Ok(());
    }
    let left = import(site)?;
    let every = all(site);
    if every.is_empty() && !page.holds_file() {
        return Ok(());
    }
    let open = open(site);
    let labels = (
        Labels::of(Some(site), PRIORITIES),
        Labels::of(Some(site), TAGS),
    );
    let (drafts, ideas): (Vec<&Kept>, Vec<&Kept>) =
        open.iter().partition(|k| k.draft.kind == Kind::Draft);
    let mut text = format!("# Drafting table\n\n{HEAD}\n\n");
    let elsewhere = trail::elsewhere(site, &page);
    if !drafts.is_empty() {
        text.push_str(&rows("Draft", &drafts, &page, &every, &labels));
        text.push('\n');
    }
    if !ideas.is_empty() {
        text.push_str("## Ideas\n\n");
        text.push_str(&rows("Idea", &ideas, &page, &every, &labels));
        text.push('\n');
    }
    text.push_str("---\n");
    if left.is_empty() && open.is_empty() {
        text.push_str("\n(empty)\n");
    } else if !left.is_empty() {
        text.push('\n');
        text.push_str(&left);
    }
    if !elsewhere.is_empty() {
        text = nav::set(&text, &elsewhere);
    }
    if fs::read_to_string(&page).is_ok_and(|now| now == text) {
        return Ok(());
    }
    write::replace(&page, &text).map_err(|e| io("writing", &page, &e))
}

/// The lines of the table that are no draft and no idea, each with its number: text that stays
/// there because nothing can take it.
#[must_use]
pub fn strays(site: &Site) -> Vec<(usize, String)> {
    if folder(site).is_none() {
        return Vec::new();
    }
    let Some(text) = table(site).and_then(|t| fs::read_to_string(t).ok()) else {
        return Vec::new();
    };
    let inbox = read(&text);
    let rule = inbox.rule.unwrap_or(0);
    inbox
        .paragraphs
        .into_iter()
        .filter(|(line, _)| *line > rule)
        .collect()
}
