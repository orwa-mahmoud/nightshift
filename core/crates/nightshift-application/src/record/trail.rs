//! The way from one record to the next: a decision, the draft it became, the plan or run whose
//! item took it up, and that item's receipt. Each record links its index, the open ones beside it
//! and the other steps. A record that moves keeps its links: one that no longer opens is pointed at
//! where the record it names is now, found by its id.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use nightshift_domain::path_text::folder_of;
use nightshift_domain::path_text::name_of;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use nightshift_domain::archive::{has_scheme, links, resolve};
use nightshift_domain::layout::shift_of;
use nightshift_domain::list_files::{CONTRACT_FILE, ITEMS_FOLDER, ONE_FILE_LIST};
use nightshift_domain::naming::keys;
use nightshift_domain::nav;
use nightshift_domain::path_text::relative;
use nightshift_domain::url_text::percent_decoded;
use nightshift_domain::{carry, decision, path_text, punch, record};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::receipt_files::{revise_keeping_time, rewrite_keeping_time};
use crate::record::revise::{self, Revised, ATTEMPTS};

/// Folders that hold no record a person reads: the runtime's own, worktrees and exports.
const SKIPPED: [&str; 3] = [
    nightshift_domain::layout::RUNTIME_FOLDER,
    "worktrees",
    "support",
];

/// Which record a page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Decision,
    Snag,
    Draft,
    Receipt,
    /// A plan, or a shift's punch list, by how far its items have come: staged, filed, running.
    List(u8),
    /// The file of one item of such a list.
    Item(u8),
    /// A page that lists decisions, snags or drafts.
    Index,
    Other,
}

/// One Markdown page of the records, by its path from the records folder.
struct Page {
    rel: String,
    kind: Kind,
    /// The id its file's name ends with; empty for a page that is no single record.
    id: String,
    text: String,
}

/// Where an item of a list is, and the records its lines link to.
struct Item {
    list: String,
    /// The item's own file, and nothing after it; else the list, and the item's place in it.
    file: String,
    place_in_file: String,
    /// What people call the list.
    place: String,
    from: Vec<String>,
    stage: u8,
}

/// Every page under the records folder, and what is found by id.
struct Records {
    root: PathBuf,
    /// The archive root, relative to the records folder.
    archive: String,
    pages: Vec<Page>,
    items: BTreeMap<String, Item>,
    /// Each decision, draft and receipt by its file's name.
    named: HashMap<String, String>,
    /// Where each list is, by the file name its plan has, and how far it has come.
    lists: HashMap<String, (u8, String)>,
    /// The ids of the records each draft came from, by the draft's page.
    came_from: BTreeMap<String, Vec<String>>,
}

/// The path a link in the page at `rel` names, and its fragment; `None` for a link that leaves
/// the records: a web address, an absolute path or a place on the same page.
fn named_path(rel: &str, target: &str) -> Option<(String, String)> {
    let (path, fragment) = target.split_once('#').unwrap_or((target, ""));
    if path.is_empty() || path_text::is_absolute(path) || has_scheme(path) {
        return None;
    }
    Some((
        resolve(
            folder_of(rel),
            &percent_decoded(path).unwrap_or_else(|| path.to_owned()),
        ),
        fragment.to_owned(),
    ))
}

/// The targets of the links in `text`.
fn targets(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    links(text, |target| {
        out.push(target.to_owned());
        target.to_owned()
    });
    out
}

/// The ids of the decisions, snags and drafts `text` links to.
#[must_use]
pub fn records_in(text: &str) -> Vec<String> {
    targets(text)
        .iter()
        .filter_map(|t| {
            let path = t.split('#').next().unwrap_or_default();
            let folder = name_of(folder_of(path));
            ["decisions", "snags", "drafts"]
                .contains(&folder)
                .then(|| decision::file_id(name_of(path)))?
        })
        .collect()
}

/// `text` with its relative links still reaching what they named once it moves from the folder
/// `from` to the folder `to`, both inside the records folder.
#[must_use]
pub fn moved(site: &Site, text: &str, from: &Path, to: &Path) -> String {
    let inside = |p: &Path| p.strip_prefix(site.state().root()).map(Path::to_path_buf);
    let (Ok(from), Ok(to)) = (inside(from), inside(to)) else {
        return text.to_owned();
    };
    if from == to {
        return text.to_owned();
    }
    let [from, to] = [from, to].map(|p| crate::project::paths::shown(&p));
    relinked(text, &from, &to)
}

/// `text` with its relative links written for the folder `to` instead of the folder `from`, both seen
/// from one folder that holds them.
#[must_use]
pub fn relinked(text: &str, from: &str, to: &str) -> String {
    let moved = links(text, |target| {
        let (path, fragment) = target
            .find('#')
            .map_or((target, ""), |at| target.split_at(at));
        if path.is_empty() || path_text::is_absolute(path) || has_scheme(path) {
            return target.to_owned();
        }
        match resolve(from, path) {
            rel if rel.is_empty() => target.to_owned(),
            rel => format!("{}{fragment}", relative(to, &rel)),
        }
    });
    if text.ends_with('\n') {
        moved
    } else {
        moved.trim_end_matches('\n').to_owned()
    }
}

/// The folders each kind of record lives in, as this workspace lays them out.
struct Places {
    plans: String,
    drafts: String,
    /// The name of the folder an archived shift keeps the drafts closed on it in.
    filed_drafts: String,
    archive: String,
    /// The name of the file a plan's folder keeps its identity in, as a plan and as a shift.
    identity: String,
    indexes: [String; 2],
}

impl Places {
    fn of(site: &Site) -> Option<Self> {
        let rel = |p: PathBuf| {
            p.strip_prefix(site.state().root())
                .map_or_default(crate::project::paths::shown)
        };
        let named = |key: &str| {
            site.layout()
                .relative(key, "")
                .map_or_default(|rel| name_of(&rel).to_owned())
        };
        Some(Self {
            plans: rel(site.path("plans")?),
            drafts: rel(site.path("drafts")?),
            archive: rel(crate::filing::archive::root(site)?),
            filed_drafts: named("shift-drafts"),
            identity: named("plan-identity"),
            indexes: [
                rel(site.path("decision-index")?),
                rel(site.path("drafting-table")?),
            ],
        })
    }
    /// How far the items of the list in the folder `shift` have come: staged, filed or running.
    fn stage(&self, shift: &str, filed: bool) -> u8 {
        if folder_of(shift) == self.plans {
            0
        } else if filed {
            1
        } else {
            2
        }
    }

    fn kind(&self, rel: &str) -> Kind {
        let folder = folder_of(rel);
        let filed = rel
            .strip_prefix(&self.archive)
            .is_some_and(|r| r.starts_with('/'));
        let stage = |shift: &str| self.stage(shift, filed);
        if [CONTRACT_FILE, ONE_FILE_LIST].contains(&name_of(rel)) {
            Kind::List(stage(folder))
        } else if name_of(folder) == ITEMS_FOLDER {
            Kind::Item(stage(folder_of(folder)))
        } else if self.indexes.iter().any(|i| i == rel) || is_log(rel) && folder.ends_with("inbox")
        {
            Kind::Index
        } else if folder == self.drafts || filed && name_of(folder) == self.filed_drafts {
            Kind::Draft
        } else if folder.ends_with("inbox/decisions") {
            Kind::Decision
        } else if folder.ends_with("inbox/snags") {
            Kind::Snag
        } else if name_of(folder) == "receipts" {
            Kind::Receipt
        } else {
            Kind::Other
        }
    }
}

impl Records {
    fn read(site: &Site) -> Option<Self> {
        let places = Places::of(site)?;
        let root = site.state().root().to_path_buf();
        let mut out = Self {
            pages: Vec::new(),
            items: BTreeMap::new(),
            named: HashMap::new(),
            lists: HashMap::new(),
            came_from: BTreeMap::new(),
            archive: places.archive.clone(),
            root,
        };
        let mut stack = vec![String::new()];
        while let Some(dir) = stack.pop() {
            out.read_folder(&places, &dir, &mut stack);
        }
        out.pages.sort_by(|a, b| a.rel.cmp(&b.rel));
        out.index(&places);
        Some(out)
    }

    fn read_folder(&mut self, places: &Places, dir: &str, stack: &mut Vec<String>) {
        let here = self.root.join(dir);
        let all = || -> Vec<fs::DirEntry> {
            fs::read_dir(&here)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .collect()
        };
        let mut entries = all();
        if entries
            .iter()
            .any(|e| revise::is_aside(&e.file_name().to_string_lossy()))
        {
            // One whose writer still runs is that writer's to finish.
            if let Err(e) = revise::recover(&here) {
                eprintln!("ns: {e}");
            }
            entries = all();
        }
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                // What sits in a receipt's own folder is evidence, kept as it was taken.
                let evidence = name_of(dir) == "receipts";
                if !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) && !evidence {
                    stack.push(rel);
                }
                continue;
            }
            let markdown = Path::new(&name).extension().is_some_and(|e| e == "md");
            let readable = kind.is_file() && markdown && !name.ends_with(".original.md");
            // A page that cannot be read as text is Doctor's to name; nothing is written to it.
            let Some(text) = readable
                .then(|| fs::read_to_string(entry.path()).ok())
                .flatten()
            else {
                continue;
            };
            let kind = places.kind(&rel);
            let one = matches!(
                kind,
                Kind::Decision | Kind::Snag | Kind::Draft | Kind::Receipt
            );
            self.pages.push(Page {
                id: one
                    .then(|| decision::file_id(&name))
                    .flatten()
                    .unwrap_or_default(),
                rel,
                kind,
                text,
            });
        }
    }

    fn index(&mut self, places: &Places) {
        let pages = std::mem::take(&mut self.pages);
        for page in &pages {
            if page.kind == Kind::Draft {
                let from = records_in(&record::get(&page.text, "from"));
                self.came_from.insert(page.rel.clone(), from);
            }
            if let Kind::List(stage) = page.kind {
                self.index_list(places, page, stage);
            } else if !page.id.is_empty() {
                // One still live is the record; a copy filed beside it is not.
                let name = name_of(&page.rel).to_owned();
                let live = !page.rel.starts_with(&format!("{}/", places.archive));
                if live || !self.named.contains_key(&name) {
                    self.named.insert(name, page.rel.clone());
                }
            }
        }
        self.pages = pages;
    }

    /// Where a list is and the items it holds, unless one further along holds them already.
    fn index_list(&mut self, places: &Places, page: &Page, stage: u8) {
        let list = self.root.join(&page.rel);
        let text = crate::shift::punch_file::shown(&list);
        let called = punch::shift_name(&text);
        let place = if called.is_empty() {
            name_of(folder_of(&page.rel)).to_owned()
        } else {
            called
        };
        for plan in self
            .folders_of(places, page, stage)
            .unwrap_or_else(|| keys(&place))
        {
            if self.lists.get(&plan).is_none_or(|known| known.0 < stage) {
                self.lists.insert(plan, (stage, page.rel.clone()));
            }
        }
        let files = crate::shift::punch_file::item_files(&list);
        for id in punch::item_ids(&text) {
            if self
                .items
                .get(&id)
                .is_some_and(|known| known.stage >= stage)
            {
                continue;
            }
            let lines = punch::item_text(&text, Some(&id)).unwrap_or_default();
            let file = crate::shift::punch_file::file_of(&files, &id)
                .unwrap_or(&list)
                .strip_prefix(&self.root)
                .map_or_else(|_| page.rel.clone(), crate::project::paths::shown);
            let item = Item {
                list: page.rel.clone(),
                place_in_file: if file == page.rel {
                    id.clone()
                } else {
                    String::new()
                },
                file,
                place: place.clone(),
                from: records_in(&lines),
                stage,
            };
            self.items.insert(id, item);
        }
    }

    /// The names of the plan's folder the list at `page` is or was in; `None` for a list of an
    /// earlier release, which did not keep them.
    fn folders_of(&self, places: &Places, page: &Page, stage: u8) -> Option<Vec<String>> {
        let folder = folder_of(&page.rel);
        let identity = self.root.join(folder).join(&places.identity);
        let mut names =
            crate::planning::plans::identity_at(&identity).map_or_default(|i| i.folders);
        if stage == 0 {
            names.push(name_of(folder).to_owned());
        }
        (!names.is_empty()).then_some(names)
    }

    /// The page at `rel`.
    fn page(&self, rel: &str) -> Option<&Page> {
        let at = self
            .pages
            .binary_search_by(|page| page.rel.as_str().cmp(rel));
        at.ok().map(|at| &self.pages[at])
    }

    /// The target a link of `page` has now: as it is while it opens, else where what it names went.
    fn target_now(&self, page: &Page, target: &str, moves: &[(String, String)]) -> String {
        let Some((path, fragment)) = named_path(&page.rel, target) else {
            return target.to_owned();
        };
        let outside = path.starts_with("..");
        let found = if outside {
            None
        } else if self.page(&path).is_some() || self.root.join(&path).is_there() {
            self.item_gone_from(&path, &fragment)
        } else {
            self.item_named(&path, &fragment).or_else(|| {
                self.went_to(page, &path, moves)
                    .map(|rel| (rel, fragment.clone()))
            })
        };
        let Some((rel, fragment)) = found else {
            return target.to_owned();
        };
        let path = relative(folder_of(&page.rel), &rel)
            .replace('%', "%25")
            .replace(' ', "%20")
            .replace('#', "%23");
        if fragment.is_empty() {
            path
        } else {
            format!("{path}#{fragment}")
        }
    }

    /// Where the item that a link to nothing names is now: the one its fragment names, or the one
    /// whose own file `path` was.
    fn item_named(&self, path: &str, fragment: &str) -> Option<(String, String)> {
        if let Some(item) = self.items.get(fragment) {
            return Some((item.file.clone(), item.place_in_file.clone()));
        }
        let id = (name_of(folder_of(path)) == ITEMS_FOLDER)
            .then(|| decision::file_id(name_of(path)))??;
        let item = self.items.get(&id)?;
        let within = if item.place_in_file.is_empty() {
            fragment
        } else {
            &item.place_in_file
        };
        Some((item.file.clone(), within.to_owned()))
    }

    /// Where the item `id` is now, when the list at `path` is still there and holds it no longer.
    fn item_gone_from(&self, path: &str, id: &str) -> Option<(String, String)> {
        let item = self.items.get(id).filter(|item| item.list != path)?;
        let page = self.page(path)?;
        let gone = matches!(page.kind, Kind::List(_))
            && !punch::item_ids(&crate::shift::punch_file::shown(&self.root.join(path)))
                .contains(&id.to_owned());
        gone.then(|| (item.file.clone(), item.place_in_file.clone()))
    }

    /// Where what a link of `page` names is now, when nothing is at `path` any more.
    fn went_to(&self, page: &Page, path: &str, moves: &[(String, String)]) -> Option<String> {
        // A receipt is found by its item's id when its name followed the item's title. A folder of
        // the same name holds the item's evidence, and the receipt is not that.
        let renamed = || {
            let name = name_of(path).strip_suffix(".md")?;
            let id = decision::file_id(name)?;
            (name_of(folder_of(path)) == "receipts")
                .then(|| self.receipt_of(&id))
                .flatten()
        };
        if let Some(rel) = self.named.get(name_of(path)).or_else(renamed) {
            return Some(rel.clone());
        }
        let there = |rel: &String| self.root.join(rel).is_there();
        let filed = moves
            .iter()
            .filter_map(|(from, filed)| {
                if path == from {
                    return Some(filed.clone());
                }
                let rest = path.strip_prefix(&format!("{from}/"))?;
                Some(format!("{filed}/{rest}"))
            })
            .find(there);
        if filed.is_some() {
            return filed;
        }
        // A plan that became a shift, linked with no item: its folder, or a plan file of an
        // earlier layout.
        let plan_dir = folder_of(path);
        let plan = if name_of(folder_of(plan_dir)) == nightshift_domain::layout::PLANS_FOLDER {
            Some(name_of(plan_dir))
        } else if name_of(plan_dir) == nightshift_domain::layout::PLANS_FOLDER {
            name_of(path).strip_suffix(".md")
        } else {
            None
        };
        if let Some((_, rel)) = plan.and_then(|key| self.lists.get(key)) {
            return Some(rel.clone());
        }
        // A filed page that names its own shift where it was live: the shift's records sit
        // directly in its archive folder.
        let group = page
            .rel
            .strip_prefix(&format!("{}/", self.archive))?
            .split('/')
            .next()?;
        let inside = nightshift_domain::layout::filed_rel(path);
        (inside != path)
            .then(|| format!("{}/{group}/{inside}", self.archive))
            .filter(there)
    }

    fn of_kind(&self, kind: Kind) -> impl Iterator<Item = &Page> {
        self.pages
            .iter()
            .filter(move |p| p.kind == kind && !p.id.is_empty())
    }

    /// The link from `page` to another page.
    fn link(page: &Page, label: &str, rel: &str, fragment: &str) -> String {
        let mut target = relative(folder_of(&page.rel), rel);
        if !fragment.is_empty() {
            target.push('#');
            target.push_str(fragment);
        }
        nav::link(label, &target)
    }

    /// The decisions and snags the draft at `page` came from, and the drafts made from the record there.
    fn origins(&self, page: &Page) -> Vec<&Page> {
        let came_from = |p: &Page| self.came_from.get(&p.rel).map_or(&[][..], Vec::as_slice);
        if page.kind == Kind::Draft {
            return came_from(page)
                .iter()
                .filter_map(|id| {
                    let mut sources = self.of_kind(Kind::Decision).chain(self.of_kind(Kind::Snag));
                    sources.find(|p| p.id == *id)
                })
                .collect();
        }
        self.of_kind(Kind::Draft)
            .filter(|one| came_from(one).contains(&page.id))
            .collect()
    }

    /// The other steps of the way a decision, a snag or a draft is on: the item a snag was found on,
    /// where it came from, the draft, the item that took it up and that item's receipt.
    fn steps(&self, page: &Page) -> Vec<String> {
        let origins = self.origins(page);
        let mut out: Vec<String> = self
            .found_on(page)
            .map(|item| Self::link(page, "Item", &item.rel, ""))
            .into_iter()
            .collect();
        out.extend(origins.iter().map(|one| {
            let word = match one.kind {
                Kind::Draft => "Draft",
                Kind::Snag => "Snag",
                _ => "Decision",
            };
            Self::link(page, word, &one.rel, "")
        }));
        let mut ids = vec![&page.id];
        ids.extend(
            origins
                .iter()
                .filter(|p| p.kind == Kind::Draft)
                .map(|p| &p.id),
        );
        for (id, item) in &self.items {
            if !item.from.iter().any(|f| ids.contains(&f)) {
                continue;
            }
            let place = format!("In {}", item.place);
            out.push(Self::link(page, &place, &item.file, &item.place_in_file));
            if let Some(rel) = self.receipt_of(id) {
                out.push(Self::link(page, "Receipt", rel, ""));
            }
        }
        out
    }

    /// The file of the item the snag at `page` was found on, in the shift that keeps both.
    fn found_on(&self, page: &Page) -> Option<&Page> {
        if page.kind != Kind::Snag {
            return None;
        }
        let number = nightshift_domain::finding::item_named(&record::get(&page.text, "item"))?;
        let items = format!(
            "{}/{ITEMS_FOLDER}",
            folder_of(folder_of(folder_of(&page.rel)))
        );
        self.pages.iter().find(|one| {
            matches!(one.kind, Kind::Item(_))
                && folder_of(&one.rel) == items
                && name_of(&one.rel).split('-').next().map(str::parse) == Some(Ok(number))
        })
    }

    fn receipt_of(&self, id: &str) -> Option<&String> {
        self.named.values().find(|rel| {
            name_of(folder_of(rel)) == "receipts"
                && decision::file_id(name_of(rel)).as_deref() == Some(id)
        })
    }
}

/// How the records of one kind are listed: the page that lists them, the open ones in its order,
/// and what one is called.
struct Listed {
    index: String,
    open: Vec<String>,
    word: &'static str,
}

impl Listed {
    /// The navigation line of `page`.
    fn line(&self, records: &Records, page: &Page) -> String {
        let mut out = vec![Records::link(page, "Index", &self.index, "")];
        if let Some(at) = self.open.iter().position(|rel| *rel == page.rel) {
            let beside = [
                (at.checked_sub(1), format!("← previous {}", self.word)),
                (Some(at + 1), format!("next {} →", self.word)),
            ];
            for (at, label) in beside {
                if let Some(rel) = at.and_then(|at| self.open.get(at)) {
                    out.push(Records::link(page, &label, rel, ""));
                }
            }
        }
        out.extend(records.steps(page));
        out.join(" · ")
    }
}

/// Whether the list in the folder `rel` belongs to a shift that has started: its contract and items are on
/// record then, and only its boxes change.
fn started(root: &Path, rel: &str) -> bool {
    let run = root
        .join(rel)
        .join(nightshift_domain::layout::RUNTIME_FOLDER);
    ["shift-policy.json", ".shift-armed"]
        .iter()
        .any(|f| run.join(f).is_there())
}

/// The text of `page` with every link opening what it names, and its navigation: where it stands
/// among the records it is `listed` with, or, on a page that lists records, the pages beside it.
fn text_now(
    site: &Site,
    records: &Records,
    page: &Page,
    listed: Option<&Listed>,
    moves: &[(String, String)],
) -> String {
    let mut changed = false;
    let mut text = links(&page.text, |target| {
        let now = records.target_now(page, target, moves);
        changed |= now != target;
        now
    });
    if !changed {
        text.clone_from(&page.text);
    }
    if let Some(listed) = listed.filter(|_| !page.id.is_empty()) {
        return nav::set(&text, &listed.line(records, page));
    }
    if page.kind != Kind::Index {
        return text;
    }
    let line = elsewhere(site, &records.root.join(&page.rel));
    if line.is_empty() {
        nav::without(&text)
    } else {
        nav::set(&text, &line)
    }
}

/// Whether people and agents add lines to the page at `rel` whenever they find something.
fn is_log(rel: &str) -> bool {
    ["snag-log.md", "parking-lot.md"].contains(&name_of(rel))
}

/// Write `page` with its links and navigation as they are now; one edited since it was read is
/// read again first.
fn write_now(
    site: &Site,
    records: &Records,
    page: &Page,
    listed: Option<&Listed>,
    moves: &[(String, String)],
) -> Result<(), String> {
    let file = records.root.join(&page.rel);
    let failed = |e: std::io::Error| format!("writing {}: {e}", page.rel);
    let mut read = page.text.clone();
    for _ in 0..ATTEMPTS {
        let page = Page {
            rel: page.rel.clone(),
            kind: page.kind,
            id: page.id.clone(),
            text: read,
        };
        let text = text_now(site, records, &page, listed, moves);
        if text == page.text {
            return Ok(());
        }
        if is_log(&page.rel) {
            if revise_keeping_time(&file, &page.text, &text).map_err(failed)? == Revised::Done {
                return Ok(());
            }
        } else if fs::read_to_string(&file).map_err(failed)? == page.text {
            return rewrite_keeping_time(&file, &text).map_err(failed);
        }
        read = fs::read_to_string(&file).map_err(failed)?;
    }
    Err(format!("{} is edited again and again", page.rel))
}

/// Bring every record's links up to date: point the ones that no longer open at where the record
/// is now, with `moves` naming folders and records that just moved, and write the navigation of each decision
/// and draft. The caller holds the site lock.
///
/// # Errors
/// A record could not be written.
pub fn refresh_held(site: &Site, moves: &[(String, String)]) -> Result<(), String> {
    let Some(mut records) = Records::read(site) else {
        return Ok(());
    };
    let index = site.path("decision-index").filter(|p| !p.holds_file());
    if index.is_some() && records.of_kind(Kind::Decision).next().is_some() {
        crate::record::decision_pages::index_page(site)?;
        records = Records::read(site).unwrap_or(records);
    }
    let rel = |p: &Path| {
        p.strip_prefix(&records.root)
            .map_or_default(crate::project::paths::shown)
    };
    // A line naming two neighbours changes two more files with every new record, which makes
    // teammates' branches conflict, so a shared project's records name only their index.
    let beside = |shared: bool, open: Vec<String>| if shared { Vec::new() } else { open };
    let index = |key: &str| site.path(key).map_or_default(|p| rel(&p));
    let decisions = Listed {
        index: index("decision-index"),
        open: beside(
            crate::filing::archive::site_shares(site, "receipts"),
            crate::record::decision_pages::open_in_order(site, |rel| {
                records.page(rel).map(|page| page.text.clone())
            }),
        ),
        word: "decision",
    };
    let drafts = Listed {
        index: index("drafting-table"),
        open: beside(
            crate::filing::archive::site_shares(site, "drafts"),
            crate::planning::drafts::listed(site)
                .iter()
                .map(|k| rel(&k.file))
                .collect(),
        ),
        word: "draft",
    };
    // The clone that worked a shift last writes its pages, so a mere look at it changes no file that
    // Git shares; one that moves records mends their links whoever wrote them.
    let mut others: BTreeMap<&str, bool> = BTreeMap::new();
    let mut theirs = |rel| {
        moves.is_empty()
            && shift_of(rel).is_some_and(|shift| {
                *others.entry(shift).or_insert_with(|| {
                    crate::checkout::shared_shift::comes_from_others(&site.for_shift(shift))
                })
            })
    };
    for page in &records.pages {
        let of_started = match page.kind {
            Kind::List(2) => started(&records.root, folder_of(&page.rel)),
            Kind::Item(2) => started(&records.root, folder_of(folder_of(&page.rel))),
            _ => false,
        };
        if theirs(&page.rel) || of_started {
            continue;
        }
        let snags = Listed {
            index: format!(
                "{}/{}",
                folder_of(folder_of(&page.rel)),
                nightshift_domain::snag::LOG
            ),
            open: Vec::new(),
            word: "snag",
        };
        let listed = match page.kind {
            Kind::Snag if !carry::is_reference(&page.text) => Some(&snags),
            Kind::Decision
                if !decision::is_notice(&page.text) && !carry::is_reference(&page.text) =>
            {
                Some(&decisions)
            }
            Kind::Draft => Some(&drafts),
            _ => None,
        };
        write_now(site, &records, page, listed, moves)?;
    }
    Ok(())
}

/// As [`refresh_held`], taking the site lock.
///
/// # Errors
/// The lock is busy, or a record could not be written.
pub fn refresh(site: &Site, moves: &[(String, String)]) -> Result<(), String> {
    let _held = crate::planning::drafts::hold(site)?;
    refresh_held(site, moves)
}

/// The links a receipt carries back to what its item came from: the item in `list`, the draft it
/// was and the decision behind it. Nothing for an item of an earlier layout's list that came from
/// neither.
#[must_use]
pub fn behind(list: &Path, receipt: &Path, id: &str) -> Vec<String> {
    let own = crate::shift::punch_file::item_file(list, id);
    let Ok(text) = crate::shift::punch_file::read(list) else {
        return Vec::new();
    };
    let lines = punch::item_text(&text, Some(id)).unwrap_or_default();
    let shown = |p: &Path| crate::project::paths::shown(p);
    let (list, receipt) = (shown(list), shown(receipt));
    let linked = |from: &str, text: &str, folder: &str| -> Vec<String> {
        targets(text)
            .iter()
            .filter_map(|t| {
                let (path, _) = named_path(from.trim_start_matches('/'), t)?;
                let path = if from.starts_with('/') {
                    format!("/{path}")
                } else {
                    path
                };
                (name_of(folder_of(&path)) == folder && is_plain_file(Path::new(&path)))
                    .then_some(path)
            })
            .collect()
    };
    let drafts = linked(&list, &lines, "drafts");
    let mut decisions = linked(&list, &lines, "decisions");
    for draft in &drafts {
        let from = fs::read_to_string(draft).map_or_default(|t| record::get(&t, "from"));
        decisions.extend(linked(draft, &from, "decisions"));
    }
    let in_the_list = own == Path::new(&list);
    if lines.is_empty() || in_the_list && drafts.is_empty() && decisions.is_empty() {
        return Vec::new();
    }
    let dir = folder_of(&receipt);
    let item = if in_the_list {
        format!("{}#{id}", relative(dir, &list))
    } else {
        relative(dir, &shown(&own))
    };
    let mut out = vec![nav::link("Item", &item)];
    let each = [("Draft", drafts), ("Decision", decisions)];
    for (label, paths) in each {
        out.extend(paths.iter().map(|p| nav::link(label, &relative(dir, p))));
    }
    out
}

/// The line a page of decisions or drafts opens with: the project's other pages, and the plans
/// waiting in staging. `page` is where it is written; a filed page leaves the plans out, so that
/// history does not change with what waits today, and so does a page Git shares, which would change
/// in every clone with each plan somebody writes or starts. Empty when there is nothing else to open.
#[must_use]
pub fn elsewhere(site: &Site, page: &Path) -> String {
    let Some(dir) = page.parent().map(|d| d.display().to_string()) else {
        return String::new();
    };
    let mut out = Vec::new();
    let mut to = |label: &str, file: &Path| {
        if file != page {
            out.push(nav::link(
                label,
                &crate::project::paths::relative(&dir, &file.display().to_string()),
            ));
        }
    };
    for (label, key) in [
        ("Decisions", "decision-index"),
        ("Drafts", "drafting-table"),
    ] {
        if let Some(file) = site.path(key).filter(|p| p.holds_file()) {
            to(label, &file);
        }
    }
    let filed = crate::filing::archive::root(site).is_some_and(|root| page.starts_with(root));
    let plans: Vec<PathBuf> = if filed || crate::filing::archive::shares(site, page) {
        Vec::new()
    } else {
        crate::planning::plans::waiting(site)
            .iter()
            .map(|w| w.list(site))
            .collect()
    };
    for plan in plans {
        let name = crate::shift::punch_file::read(&plan).map_or_default(|t| punch::shift_name(&t));
        if !name.is_empty() {
            to(&format!("Plan: {name}"), &plan);
        }
    }
    out.join(" · ")
}
