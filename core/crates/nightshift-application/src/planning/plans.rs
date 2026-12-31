//! The plans under `plans/`, one folder each from the first planning session until Start moves the
//! folder whole into `shifts/`: where a plan is, its identity, its name following its title, and
//! a new plan started from the shipped template or from a shift's open items.
//!
//! Every reader and writer of a waiting plan finds it here: the Plan Room, the app, the CLI, the
//! skills' verbs, imports and scheduled starts.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::fits;
use nightshift_domain::layout::shift_name_ok;
use nightshift_domain::list_files::{CONTRACT_FILE, HOME_FILE, ITEMS_FOLDER};
use nightshift_domain::naming::{is_device, keys, same_title, slug};
use nightshift_domain::normal_form::composed;
use nightshift_domain::plan::{self, Split};
use nightshift_domain::punch::{shift_name, shift_name_or};

use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::record::shared_text::kept;
use crate::system::clock;
use crate::system::write;

/// The digits of a plan's identity.
const IDENTITY_DIGITS: usize = 16;

/// What makes a plan the same plan through every rename and its move into a shift: an id given
/// before its final title is known, when the plan was made, for a plan made from earlier work, the
/// identity of the plan or shift it came from, and the names of the folders it waited in and left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub id: String,
    /// When the plan was made, as a UNIX epoch; `None` in a record that does not say.
    pub created: Option<i64>,
    pub source: Option<String>,
    pub folders: Vec<String>,
}

impl Identity {
    /// A new identity, made from `source` when the plan comes from earlier work.
    #[must_use]
    pub fn fresh(source: Option<String>) -> Self {
        Self {
            id: crate::record::ids::random_hex(IDENTITY_DIGITS),
            created: None,
            source: source.filter(|s| !s.is_empty()),
            folders: Vec::new(),
        }
    }

    /// The identity every reader draws from `name` alike.
    #[must_use]
    pub fn drawn_from(name: &str) -> Self {
        let mut id = nightshift_domain::digest::sha256_hex(name.as_bytes());
        id.truncate(IDENTITY_DIGITS);
        Self {
            id,
            created: None,
            source: None,
            folders: Vec::new(),
        }
    }

    /// The identity a record file holds: `id=`, an optional `created=` and `source=` line, and a
    /// `folder=` line for each folder it left.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let all = |k: &'static str| {
            text.lines()
                .map(nightshift_domain::line_ends::bare)
                .filter_map(move |l| l.strip_prefix(k)?.strip_prefix('='))
        };
        let id = |k: &'static str| {
            all(k)
                .next()
                .filter(|v| {
                    !v.is_empty() && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
                .map(str::to_owned)
        };
        Some(Self {
            id: id("id")?,
            created: all("created").next().and_then(clock::recorded_at),
            source: id("source"),
            folders: all("folder")
                .filter(|name| shift_name_ok(name))
                .map(str::to_owned)
                .collect(),
        })
    }

    /// The record file's text.
    #[must_use]
    pub fn text(&self) -> String {
        let created = self.created.and_then(clock::utc_moment_at);
        std::iter::once(("id", &self.id))
            .chain(created.iter().map(|c| ("created", c)))
            .chain(self.source.iter().map(|s| ("source", s)))
            .chain(self.folders.iter().map(|f| ("folder", f)))
            .map(|(k, v)| format!("{k}={v}\n"))
            .collect::<Vec<_>>()
            .concat()
    }

    /// Whether the plan waited in the folder `name` and left it.
    #[must_use]
    pub fn left(&self, name: &str) -> bool {
        self.folders.iter().any(|f| composed(f) == composed(name))
    }
}

/// The identity recorded at `file`, when it is a plain file that holds one.
#[must_use]
pub fn identity_at(file: &Path) -> Option<Identity> {
    is_plain_file(file)
        .then(|| fs::read_to_string(file).ok())
        .flatten()
        .and_then(|t| Identity::parse(&t))
}

/// The files in the folder `dir` itself.
fn files_in(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| is_plain_file(p))
}

/// The earliest date the files in the folder `dir` still show, as a UNIX epoch. The folder's own
/// date counts too: it stays when a save replaces a file. Folders inside it do not.
#[must_use]
pub fn earliest_date(dir: &Path) -> Option<i64> {
    std::iter::once(dir.to_path_buf())
        .chain(files_in(dir))
        .filter_map(|p| fs::metadata(p).ok())
        // Some file systems keep no date of creation.
        .flat_map(|m| [m.created().ok(), m.modified().ok()])
        .flatten()
        .filter_map(clock::epoch_of)
        .min()
}

/// One waiting plan: its folder's name and its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub key: String,
    pub dir: PathBuf,
}

/// The path of the per-plan key `key` (a `plan-*` row) inside the plan folder `folder`.
#[must_use]
pub fn path_in(site: &Site, key: &str, folder: &str) -> Option<PathBuf> {
    site.layout()
        .relative(key, folder)
        .map(|rel| site.state().root().join(rel))
}

impl Waiting {
    /// The first file of the plan's list, which becomes the shift's punch list in place.
    #[must_use]
    pub fn list(&self, site: &Site) -> PathBuf {
        path_in(site, "plan-list", &self.key).unwrap_or_else(|| self.dir.join(CONTRACT_FILE))
    }

    /// The plan's folder, inside the records folder.
    #[must_use]
    pub fn folder(&self, site: &Site) -> String {
        self.dir
            .strip_prefix(site.state().root())
            .map_or_default(crate::project::paths::shown)
    }

    /// The plan's identity, when it has one.
    #[must_use]
    pub fn identity(&self, site: &Site) -> Option<Identity> {
        path_in(site, "plan-identity", &self.key).and_then(|f| identity_at(&f))
    }

    /// The plan's identity, given one now when it has none yet.
    ///
    /// # Errors
    /// The identity could not be written.
    pub fn ensure_identity(&self, site: &Site) -> io::Result<Identity> {
        if let Some(id) = self.identity(site) {
            return Ok(id);
        }
        let file = path_in(site, "plan-identity", &self.key)
            .ok_or_else(|| io::Error::other("this layout keeps no plan identity"))?;
        let id = Identity {
            created: earliest_date(&self.dir),
            ..Identity::fresh(None)
        };
        write::replace(&file, &id.text())?;
        Ok(id)
    }

    /// When the plan was made, as a UNIX epoch: as its identity records it, else the earliest date
    /// its files still show.
    #[must_use]
    pub fn created(&self, site: &Site) -> Option<i64> {
        self.identity(site)
            .and_then(|i| i.created)
            .or_else(|| earliest_date(&self.dir))
    }

    /// When somebody last changed the plan, as a UNIX epoch: its contract, its items, or what is
    /// written beside them. Its home page is made from those, and its identity says nothing new.
    #[must_use]
    pub fn updated(&self) -> Option<i64> {
        files_in(&self.dir)
            .chain(files_in(&self.dir.join(ITEMS_FOLDER)))
            .filter(|file| {
                file.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name != HOME_FILE && !name.starts_with('.'))
            })
            .filter_map(|file| clock::changed_at(&file))
            .max()
    }

    /// Keeps the name of the plan's folder with its identity, for the folder is about to get another:
    /// what named the plan by it still finds it. A record that does not say when the plan was made
    /// says it from then on, for writing it changes the dates of the plan's files.
    ///
    /// # Errors
    /// The identity could not be written.
    pub fn leave_folder(&self, site: &Site) -> io::Result<()> {
        let mut id = self.ensure_identity(site)?;
        if id.left(&self.key) {
            return Ok(());
        }
        id.folders.push(self.key.clone());
        id.created = id.created.or_else(|| earliest_date(&self.dir));
        let file = path_in(site, "plan-identity", &self.key)
            .ok_or_else(|| io::Error::other("this layout keeps no plan identity"))?;
        write::replace(&file, &id.text())
    }

    /// The plan's title, or its folder's name when the plan names none.
    #[must_use]
    pub fn title(&self, site: &Site) -> String {
        crate::shift::punch_file::read(&self.list(site))
            .map_or_else(|_| self.key.clone(), |t| shift_name_or(&t, &self.key))
    }
}

/// The folder that holds the waiting plans, when this layout keeps one folder per plan.
#[must_use]
pub fn root(site: &Site) -> Option<PathBuf> {
    site.table().path_at(
        nightshift_domain::layout::layout_version(site.state()),
        "plan-list",
    )?;
    site.path("plans")
}

/// Every waiting plan, in key order: each folder under `plans/` that holds a plan document.
#[must_use]
pub fn waiting(site: &Site) -> Vec<Waiting> {
    let Some(dir) = root(site).filter(|d| is_plain_folder(d)) else {
        return Vec::new();
    };
    let mut out: Vec<Waiting> = fs::read_dir(&dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .filter(|e| is_plain_folder(&e.path()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| shift_name_ok(n))
            .map(|key| Waiting {
                dir: dir.join(&key),
                key,
            })
            .filter(|w| is_plain_file(&w.list(site)))
            .collect()
    });
    out.sort_by(|a, b| a.key.as_bytes().cmp(b.key.as_bytes()));
    out
}

/// The waiting plan titled `title`. Two plans are the same one when their titles read alike; a
/// folder's name only says where a plan is.
#[must_use]
pub fn titled(site: &Site, title: &str) -> Option<Waiting> {
    waiting(site)
        .into_iter()
        .find(|w| same_title(&w.title(site), title))
}

/// The waiting plan in the folder `name`, which may come back from the disk with its accents
/// written the other way.
fn in_folder(site: &Site, name: &str) -> Option<Waiting> {
    waiting(site)
        .into_iter()
        .find(|w| composed(&w.key) == composed(name))
}

/// The waiting plan that `name` names as it is now: by its folder, its title or its identity.
#[must_use]
pub fn exact(site: &Site, name: &str) -> Option<Waiting> {
    in_folder(site, name)
        .or_else(|| titled(site, name))
        .or_else(|| of_identity(site, name))
}

/// The waiting plan `name` names: as it is now, else by a folder it left, when no other plan and no
/// live shift left one of that name.
#[must_use]
pub fn find(site: &Site, name: &str) -> Option<Waiting> {
    exact(site, name).or_else(|| {
        let left = |identity: Option<Identity>| identity.is_some_and(|i| i.left(name));
        let mut plans = waiting(site).into_iter().filter(|w| left(w.identity(site)));
        let one = plans.next().filter(|_| plans.next().is_none())?;
        let started = nightshift_domain::layout::shifts(site.state());
        (!started.iter().any(|s| left(of_shift(site, s)))).then_some(one)
    })
}

/// The waiting plan `name` names.
///
/// # Errors
/// No plan waits under that name, and the plans that do.
pub fn named(site: &Site, name: &str) -> Result<Waiting, String> {
    find(site, name).ok_or_else(|| no_plan(site, name))
}

/// That no plan waits under `said`, and the plans that do.
#[must_use]
pub fn no_plan(site: &Site, said: &str) -> String {
    fits::PLAN.refusal(said, waiting(site).into_iter().map(|w| w.key))
}

/// The waiting plan something goes into under `name`: the one titled so, else the one in the folder
/// of that name. `None` when it goes into a new plan.
#[must_use]
pub fn taking(site: &Site, name: &str) -> Option<Waiting> {
    titled(site, name).or_else(|| in_folder(site, name))
}

/// The waiting plan whose identity is `id`, whatever its folder is called now.
#[must_use]
pub fn of_identity(site: &Site, id: &str) -> Option<Waiting> {
    waiting(site)
        .into_iter()
        .find(|w| w.identity(site).is_some_and(|i| i.id == id))
}

/// The plan document of the waiting plan `name`, when there is one.
#[must_use]
pub fn list_of(site: &Site, name: &str) -> Option<PathBuf> {
    find(site, name).map(|w| w.list(site))
}

/// The identity of the plan the live shift `shift` was started from.
#[must_use]
pub fn of_shift(site: &Site, shift: &str) -> Option<Identity> {
    site.for_shift(shift)
        .path("shift-identity")
        .and_then(|f| identity_at(&f))
}

/// The live shift a plan with identity `id` moved into.
#[must_use]
pub fn started(site: &Site, id: &str) -> Option<String> {
    nightshift_domain::layout::shifts(site.state())
        .into_iter()
        .find(|s| of_shift(site, s).is_some_and(|i| i.id == id))
}

/// How sure it is that a live shift was started from the plan somebody names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Was {
    /// The plan had that title, or waited in the folder of that name.
    ThatPlan,
    /// An earlier release started it and did not keep where its plan waited; its title gives that name.
    MaybeThatPlan,
}

/// Whether the live shift `shift`, titled `title`, was started from the plan `name`.
#[must_use]
pub fn was(site: &Site, shift: &str, title: &str, name: &str) -> Option<Was> {
    let plan = of_shift(site, shift).filter(|i| !i.folders.is_empty());
    let there = plan
        .as_ref()
        .map_or_else(|| composed(shift) == composed(name), |i| i.left(name));
    if there || same_title(title, name) {
        return Some(Was::ThatPlan);
    }
    (plan.is_none() && keys(title).contains(&composed(name))).then_some(Was::MaybeThatPlan)
}

/// A new plan folder `key`, holding `text` as its plan and a new identity made from `source`.
/// The folder must not exist yet.
///
/// # Errors
/// The folder exists, or a write failed; a failed write removes what it made.
pub fn create(site: &Site, key: &str, text: &str, source: Option<String>) -> io::Result<Waiting> {
    let root = root(site).ok_or_else(|| io::Error::other("this layout keeps no plan folders"))?;
    if fs::symlink_metadata(&root).is_ok_and(|m| !m.is_dir() || m.file_type().is_symlink()) {
        return Err(io::Error::other(format!(
            "{} is not a folder",
            root.display()
        )));
    }
    fs::create_dir_all(&root)?;
    let dir = root.join(key);
    fs::create_dir(&dir)?;
    let w = Waiting {
        key: key.to_owned(),
        dir: dir.clone(),
    };
    let wrote = (|| {
        let id = path_in(site, "plan-identity", key)
            .ok_or_else(|| io::Error::other("this layout keeps no plan identity"))?;
        let identity = Identity {
            created: Some(clock::epoch_now()),
            ..Identity::fresh(source)
        };
        write::replace(&id, &identity.text())?;
        let list = w.list(site);
        crate::shift::punch_file::create(&list, &kept(site, &list, text))
    })();
    if let Err(e) = wrote {
        if let Err(cleanup) = fs::remove_dir_all(&dir) {
            eprintln!("plans: could not remove {}: {cleanup}", dir.display());
        }
        return Err(e);
    }
    Ok(w)
}

/// Whether `folder` is the name a title gives, `key`, as it is or with a number after it.
fn is_name_of(folder: &str, key: &str) -> bool {
    let number = |rest: &str| {
        rest.strip_prefix('-')
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|n| rest[1..] == n.to_string())
    };
    folder
        .strip_prefix(key)
        .is_some_and(|rest| rest.is_empty() || number(rest))
}

/// The folder's name for a plan titled `title`: the one the title gives, or that name with the
/// first number that no other folder has and no other waiting plan left. `own` is the plan's folder
/// when it has one already, which keeps a name the title gives, whatever its number.
/// `None` for a title with no letters or digits.
#[must_use]
pub fn free_key(site: &Site, title: &str, own: Option<&Waiting>) -> Option<String> {
    let root = root(site)?;
    let key = slug(title);
    if let Some(kept) = own.map(|w| composed(&w.key)) {
        if !key.is_empty() && is_name_of(&kept, &key) {
            return Some(kept);
        }
    }
    let left: Vec<Identity> = waiting(site)
        .iter()
        .filter(|w| own.is_none_or(|own| own.key != w.key))
        .filter_map(|w| w.identity(site))
        .collect();
    let free = |name: &String| {
        !is_device(name) && !root.join(name).is_named() && !left.iter().any(|i| i.left(name))
    };
    (!key.is_empty())
        .then(|| {
            std::iter::once(key.clone())
                .chain((2..u32::MAX).map(|n| format!("{key}-{n}")))
                .find(free)
        })
        .flatten()
}

/// The waiting plan under the folder name its title gives, renamed when the title changed; its
/// identity and every file inside go with it. The caller refreshes the records that link to it.
///
/// # Errors
/// The rename failed.
pub fn follow_title(site: &Site, w: &Waiting) -> io::Result<Waiting> {
    let Some(key) = free_key(site, &w.title(site), Some(w)).filter(|key| *key != w.key) else {
        return Ok(w.clone());
    };
    let to = w.dir.with_file_name(&key);
    w.leave_folder(site)?;
    fs::rename(&w.dir, &to)?;
    Ok(Waiting { key, dir: to })
}

/// What starting a plan did: wrote it, or kept the one already there.
#[derive(Debug, PartialEq, Eq)]
pub enum Started {
    Wrote(PathBuf),
    Kept(PathBuf),
}

impl Started {
    /// The plan document.
    #[must_use]
    pub fn file(&self) -> &Path {
        match self {
            Self::Wrote(f) | Self::Kept(f) => f,
        }
    }

    /// The line that reports it: `wrote` or `kept`, then the plan as a message names it.
    #[must_use]
    pub fn line(&self, site: &Site) -> String {
        let shown = self.file().strip_prefix(site.state().root()).map_or_else(
            |_| self.file().display().to_string(),
            crate::project::paths::shown,
        );
        let word = if matches!(self, Self::Wrote(_)) {
            "wrote"
        } else {
            "kept"
        };
        format!("{word} {}/{shown}", site.records_name())
    }
}

/// Why a plan was not started: the exit status `plan-new` gives and the reason.
pub type Refusal = (u8, String);

/// The catalog entries a new plan from the template asks for, one left out the pick of the profile
/// it names, else the one in use; and the profile it chooses for itself and the skills its coordinator
/// works with, which a plan from a shift may name too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picks {
    pub contract: Option<String>,
    pub item_template: Option<String>,
    pub profile: Option<String>,
    pub skills: Vec<nightshift_domain::assignment::Switch>,
}

/// Where a new plan comes from.
pub enum Source<'a> {
    /// The shipped template, under this name.
    Name(&'a str),
    /// A shift's contract and open items.
    Run(&'a str),
}

/// The file a new plan's text comes from, and the identity of the work it came from; from the
/// template, the contract and the plan item template it takes, by their keys, and the contract's
/// text.
enum Origin {
    List(PathBuf, Option<String>),
    Template {
        file: PathBuf,
        contract: (String, String),
        item_template: Option<String>,
        /// The profile the plan starts from, its own or the project's.
        profile: Option<Box<nightshift_domain::profile::Profile>>,
    },
}

fn refused(code: u8, message: &str) -> Refusal {
    (code, message.to_owned())
}

/// The shift's punch list, the plan's name, and the identity of the work the plan comes from:
/// the shift's plan identity, else its shift id.
fn from_shift(site: &Site, run: &str) -> Result<(PathBuf, String, Option<String>), Refusal> {
    site.known_shift(run).map_err(|why| refused(2, &why))?;
    let one = site.for_shift(run);
    if one.is_live() {
        return Err(refused(2, &format!("{run} is armed")));
    }
    let list = one
        .path("punch-list")
        .filter(|l| is_plain_file(l) && fs::metadata(l).is_ok_and(|m| m.len() > 0));
    let list = list.ok_or_else(|| refused(2, &format!("{run} has no punch list")))?;
    let name = shift_name(&crate::shift::punch_file::read(&list).unwrap_or_default());
    let name = if name.is_empty() {
        run.to_owned()
    } else {
        name.replace(['\r', '\n'], "")
    };
    let source = of_shift(site, run).map(|i| i.id).or_else(|| {
        crate::checkout::work_target::policy_shift_id(&one).filter(|id| id != "unknown")
    });
    Ok((list, name, source))
}

/// Start a plan in a folder of its own, on the catalog entries in use; one already under its name
/// is kept as it is, with the shift's list untouched.
///
/// # Errors
/// As [`start_with`].
pub fn start(site: &Site, source: &Source<'_>) -> Result<Started, Refusal> {
    start_with(site, source, &Picks::default())
}

/// Start a plan in a folder of its own; from the template, on the catalog entries `picks` names.
/// One already under its name is kept as it is, with the shift's list untouched.
///
/// # Errors
/// The refusal `plan-new` gives: no plan folders, no shift or an armed one, no template, a catalog
/// entry it does not hold, no name to file by, a folder or file that is not plain, or a write that
/// failed.
pub fn start_with(site: &Site, source: &Source<'_>, picks: &Picks) -> Result<Started, Refusal> {
    let root = root(site).ok_or_else(|| {
        refused(
            2,
            "this project keeps its plans in an older layout; preview the move with ns migrate-state, then make it with --apply",
        )
    })?;
    let (origin, name) = origin_of(site, source, picks)?;
    let folder = site.name("plans");
    if fs::symlink_metadata(&root).is_ok_and(|m| m.file_type().is_symlink() || !m.is_dir()) {
        return Err(refused(2, &format!("{folder} is not a folder")));
    }
    if let Some(w) = titled(site, &name) {
        return Ok(Started::Kept(w.list(site)));
    }
    let key = free_key(site, &name, None).ok_or_else(|| {
        refused(
            1,
            &format!("{name} has no letters or digits to name a folder by"),
        )
    })?;
    let dir = root.join(&key);
    let text = plan_text(site, &origin, &name, &dir)
        .map_err(|_| refused(1, &format!("could not read the text for {folder}/{key}")))?;
    let profile = profile_for_plan(site, picks, &origin)?;
    let text = crate::planning::plan_choice::with_profile(&text, profile.as_ref(), &picks.skills)
        .map_err(|why| {
        refused(
            1,
            &format!("could not give {folder}/{key} what its profile holds: {why}"),
        )
    })?;
    let came_from = match &origin {
        Origin::List(_, from) => from.clone(),
        Origin::Template { .. } => None,
    };
    let w = create(site, &key, &text, came_from)
        .map_err(|e| refused(1, &format!("could not write {folder}/{key}: {e}")))?;
    let kept = match &origin {
        Origin::Template {
            contract,
            item_template,
            ..
        } => crate::planning::plan_choice::record_picks(
            site,
            &key,
            Some(&contract.0),
            item_template.as_deref(),
            picks.profile.as_deref(),
        ),
        Origin::List(list, _) => carry_rules(site, list, &key).and_then(|()| {
            crate::planning::plan_choice::record_picks(
                site,
                &key,
                None,
                None,
                picks.profile.as_deref(),
            )
        }),
    }
    .and_then(|()| {
        if let Some(profile) = picks.profile.as_deref() {
            crate::rules::profile::keep_choice(site, &w.dir, Some(profile))?;
        }
        Ok(())
    })
    .and_then(|()| hold_answers(site, &key, profile.as_ref()));
    if let Err(why) = kept {
        if let Err(e) = fs::remove_dir_all(&w.dir) {
            eprintln!("plan-new: could not remove {}: {e}", w.dir.display());
        }
        return Err(refused(1, &why));
    }
    if let (Origin::List(list, _), Source::Run(run)) = (origin, source) {
        let before = crate::shift::punch_file::read(&list).unwrap_or_default();
        take_items(site, &list, &w)?;
        close_drafts(site, (run, &before), &name, &w.list(site));
    }
    Ok(Started::Wrote(w.list(site)))
}

/// Where a new plan comes from and the name it is filed by.
///
/// # Errors
/// The shift cannot give its list, or there is no shipped template.
fn origin_of(site: &Site, source: &Source<'_>, picks: &Picks) -> Result<(Origin, String), Refusal> {
    match source {
        Source::Run(_) if picks.contract.is_some() || picks.item_template.is_some() => Err(refused(
            1,
            "a plan from a shift keeps that shift's contract; name a contract or a plan item template only for a new plan",
        )),
        Source::Run(run) => {
            chosen_profile(site, picks)?;
            let (list, name, from) = from_shift(site, run)?;
            Ok((Origin::List(list, from), name))
        }
        Source::Name(name) => {
            let root = crate::installed::plugin::root().unwrap_or_default();
            let template = root.join(crate::installed::plugin::PUNCH_LIST_TEMPLATE);
            if !template.holds_file() {
                return Err(refused(
                    1,
                    &format!("no shipped punch-list template at {}", template.display()),
                ));
            }
            let profile = chosen_profile(site, picks)?;
            let of_profile = |catalog: &str| {
                profile
                    .as_ref()
                    .and_then(|p| p.pick(catalog).map(str::to_owned))
            };
            let contract_key = picks
                .contract
                .clone()
                .or_else(|| of_profile(crate::rules::catalog::PLAN_CONTRACTS));
            let contract = crate::planning::plan_choice::contract(site, contract_key.as_deref())
                .map_err(|why| refused(1, &why))?;
            let item_key = picks
                .item_template
                .clone()
                .or_else(|| of_profile(crate::rules::catalog::PLAN_ITEMS));
            let item_template = match &item_key {
                Some(key) => Some(
                    crate::planning::plan_choice::pick(site, crate::rules::catalog::PLAN_ITEMS, Some(key))
                        .map_err(|why| refused(1, &why))?
                        .key,
                ),
                None => crate::planning::plan_choice::pick(site, crate::rules::catalog::PLAN_ITEMS, None)
                    .ok()
                    .map(|o| o.key),
            };
            Ok((
                Origin::Template {
                    file: template,
                    contract,
                    item_template,
                    profile: profile.or_else(|| of_project(site)).map(Box::new),
                },
                (*name).to_owned(),
            ))
        }
    }
}

/// The profile the new plan names, read so a key the catalog does not hold is refused before
/// anything is written; `None` when it names none.
fn chosen_profile(
    site: &Site,
    picks: &Picks,
) -> Result<Option<nightshift_domain::profile::Profile>, Refusal> {
    picks
        .profile
        .as_deref()
        .map(|key| crate::rules::profile::as_chosen(site, key))
        .transpose()
        .map_err(|why| refused(1, &why))
}

/// The profile in force for the new plan: the one it names, over the project's, else the
/// project's. `None` when neither chooses one.
fn profile_for_plan(
    site: &Site,
    picks: &Picks,
    origin: &Origin,
) -> Result<Option<nightshift_domain::profile::Profile>, Refusal> {
    if let Origin::Template { profile, .. } = origin {
        return Ok(profile.as_deref().cloned());
    }
    match chosen_profile(site, picks)? {
        Some(profile) => Ok(Some(profile)),
        None => Ok(of_project(site)),
    }
}

/// Writes the plan-room answers `profile` holds into the plan's discussion, and the evidence check
/// into its rules. A `Decided:` line already there stays. A discussion the profile does not answer
/// is not created.
fn hold_answers(
    site: &Site,
    key: &str,
    profile: Option<&nightshift_domain::profile::Profile>,
) -> Result<(), String> {
    let Some(profile) = profile else {
        return Ok(());
    };
    if let Some(check) = profile.evidence_check() {
        crate::planning::plan_choice::record_evidence_check(site, key, check)?;
    }
    let decided = profile.decided();
    if decided.is_empty() {
        return Ok(());
    }
    let file = path_in(site, "plan-discussion", key)
        .ok_or_else(|| "this layout keeps no discussion beside a plan".to_owned())?;
    let mut text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let title = named(site, key)?.title(site);
            crate::planning::plan_room::discussion_of(&title)
        }
        Err(e) => return Err(format!("{} could not be read: {e}", file.display())),
    };
    let mut added = false;
    for line in decided {
        let topic = line
            .strip_prefix("Decided: ")
            .and_then(|rest| rest.split(" — ").next())
            .unwrap_or(&line);
        let held = format!("Decided: {topic}");
        if text.lines().any(|held_line| held_line.contains(&held)) {
            continue;
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        if !crate::planning::plan_room::discusses(&text) {
            text.push_str(&crate::planning::plan_room::open_entry(
                "What the profile answers",
            ));
        }
        text.push_str("  - ");
        text.push_str(&line);
        text.push('\n');
        added = true;
    }
    if added {
        write::replace(&file, &text)
            .map_err(|e| format!("{} was not written: {e}", file.display()))?;
    }
    Ok(())
}

/// The project's profile; one that cannot be read is said on stderr.
fn of_project(site: &Site) -> Option<nightshift_domain::profile::Profile> {
    crate::rules::profile::in_force(site, None).map_or_else(
        |why| {
            eprintln!("plan-new: {why}");
            None
        },
        |found| found.map(|(_, profile)| profile),
    )
}

/// The new plan `name`, to be kept in `dir`: a shift list's contract and open items, or the
/// template filled in.
fn plan_text(site: &Site, origin: &Origin, name: &str, dir: &Path) -> io::Result<String> {
    match origin {
        Origin::List(list, _) => crate::shift::punch_file::read(list).map(|t| {
            let open = plan::split_items(&t, Split::Open);
            match list.parent() {
                Some(from) => crate::record::trail::moved(site, &open, from, dir),
                None => open,
            }
        }),
        Origin::Template {
            file,
            contract,
            profile,
            ..
        } => fs::read_to_string(file).map(|t| {
            let home = crate::filing::archive::written_home(site, "plans");
            let records = crate::filing::archive::written_records(site, &home);
            let text = plan::with_contract(&t, &contract.1);
            let text = crate::rules::profile::with_gates(site, profile.as_deref(), &text);
            plan::new_from_template(name, &plan::owner_template(&text, &home, &records, None))
        }),
    }
}

/// The new plan `key` from the shift whose punch list is `list` keeps that shift's own rules: the
/// catalog entries it started from and the settings it chose.
fn carry_rules(site: &Site, list: &Path, key: &str) -> Result<(), String> {
    let Some(from) = list.parent().and_then(|dir| {
        let rules = site.table().path_at(
            nightshift_domain::layout::layout_version(site.state()),
            "rules",
        )?;
        Some(dir.join(rules))
    }) else {
        return Ok(());
    };
    let rules = crate::rules::own_rules::read_rules(&from)?;
    if rules.is_empty() {
        return Ok(());
    }
    let mut rules = rules;
    let to = crate::planning::plan_choice::rules_file(site, key)
        .ok_or("this layout keeps no rules beside a plan")?;
    // Who works the new plan came with its list.
    rules.extend(crate::rules::own_rules::read_rules(&to)?);
    crate::rules::own_rules::write_rules(&to, &rules)
        .map_err(|e| format!("{} was not written: {e}", to.display()))?;
    let from_dir = from
        .parent()
        .ok_or("the shift's rules file has no folder")?;
    let to_dir = to
        .parent()
        .ok_or("this layout keeps no rules beside a plan")?;
    crate::rules::profile::copy_between(from_dir, to_dir)
}

/// The plan `w` exists: its open items taken out of the shift's `list`. If that fails, the plan
/// goes too, so a retry is not a kept plan that leaves the items in both places.
///
/// # Errors
/// The shift's list could not be updated.
fn take_items(site: &Site, list: &Path, w: &Waiting) -> Result<(), Refusal> {
    let left = crate::shift::punch_file::read(list).and_then(|t| {
        crate::shift::punch_file::change(list, &t, &plan::split_items(&t, Split::Rest))
    });
    if left.is_ok() {
        return Ok(());
    }
    if let Err(e) = fs::remove_dir_all(&w.dir) {
        eprintln!("plan-new: could not remove {}: {e}", w.dir.display());
    }
    Err(refused(
        1,
        &format!("could not update {}", site.name("punch-list")),
    ))
}

/// The plan at `file` holds the open items of the shift `run` now, so a draft an interrupted filing
/// had made of one of them, read from its list `before`, is closed as that plan's. The plan stands
/// whatever happens here: a draft that stays open is named with what closes it.
fn close_drafts(site: &Site, (run, before): (&str, &str), name: &str, file: &Path) {
    let begun = crate::filing::archive_journal::of(site, run).map(|j| j.shift_id);
    let Some(shift) =
        begun.or_else(|| crate::checkout::work_target::policy_shift_id(&site.for_shift(run)))
    else {
        return;
    };
    let made = crate::filing::carry_forward::drafts_made(site, &shift, before);
    if made.is_empty() {
        return;
    }
    let ids: Vec<String> = made.iter().map(|(k, _)| k.draft.id.clone()).collect();
    let closed = crate::planning::drafts::hold(site).and_then(|_held| {
        for (mut kept, id) in made {
            crate::planning::drafts::taken(&mut kept, file, name, &id)?;
        }
        crate::planning::drafts::build_held(site)
    });
    if let Err(why) = closed {
        eprintln!(
            "plan-new: the plan holds the items, and their drafts {} may still be open: {why}; close each with ns draft drop ID",
            ids.join(" ")
        );
    }
}

/// The plan something goes into under `name`, started from the shipped template when none waits.
///
/// # Errors
/// The reason `plan-new` gives.
pub fn start_named(site: &Site, name: &str) -> Result<Started, String> {
    if let Some(w) = taking(site, name) {
        return Ok(Started::Kept(w.list(site)));
    }
    start(site, &Source::Name(name)).map_err(|(_, m)| m)
}
