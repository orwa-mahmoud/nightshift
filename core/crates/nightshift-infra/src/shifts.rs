//! The live shifts under `shifts/`: their names, whether a start goes on with one and keeps its
//! rules, how a shift's folder is named by `shifts.layout` from the date, the shift and its name,
//! and the folder a plan's own folder moves into at Start, tagged on a site that shares its shifts
//! so teammates' never meet.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::rules_loader::in_force;
use crate::sharing::{self, Repo};
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// The folder the live shifts are kept in.
fn root(site: &Site) -> PathBuf {
    site.state()
        .root()
        .join(nightshift_domain::layout::shifts_folder(site.state()))
}

/// The names of the shifts still live, in name order.
#[must_use]
pub fn names(site: &Site) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root(site)).map_or_default(|e| {
        e.filter_map(Result::ok)
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect()
    });
    names.sort();
    names
}

/// Whether the shift `name` of `site` was worked before, so a start goes on with it: its plan's
/// record says it was started, it was told to stop or has ended, or its usage holds marks.
#[must_use]
pub fn goes_on(site: &Site, name: &str) -> bool {
    crate::plan_record::start_recorded(site, name)
        || crate::fence::site_paused(site)
        || crate::usage::mark_count(site) > 0
}

/// Whether a start keeps the rules of the shift `name` of `site` as they are: it goes on with a
/// shift that has a rules file of its own at `own`.
#[must_use]
pub fn keeps_its_rules(site: &Site, name: &str, own: &Path) -> bool {
    goes_on(site, name) && fs::symlink_metadata(own).is_ok()
}

/// Whether the folder of `shift` holds files in its runtime folder alone. That is no shift, but
/// what this computer kept to itself of one that a pull filed.
#[must_use]
pub fn left_behind(site: &Site, shift: &str) -> bool {
    let log = site.for_shift(shift).path("shift-log");
    let Some(runtime) = log.as_deref().and_then(Path::parent) else {
        return false;
    };
    let own = runtime.parent().unwrap_or(runtime);
    // One that cannot be read may hold anything.
    crate::shift_folder::entries(own).is_ok_and(|files| {
        !files.is_empty() && files.iter().all(|file| own.join(file).starts_with(runtime))
    })
}

/// What a Start writes into a shift's runtime folder before anybody works the shift, and Git's
/// rules keep in the clone it was started in.
const WRITTEN_BY_START: [&str; 2] = ["shift-log", "shift-policy"];

/// Whether the live shift `shift` was started in another clone and came with a pull. One that
/// cannot be told is taken to be: a shift of this clone left waiting loses nothing, and one another
/// clone works on must not be worked twice.
#[must_use]
pub fn from_another_clone(site: &Site, shift: &str) -> bool {
    pulled(site, shift).unwrap_or_else(|why| {
        eprintln!("nightshift: where the shift {shift} was started could not be told: {why}");
        true
    })
}

fn pulled(site: &Site, shift: &str) -> Result<bool, String> {
    Ok(Brought::to(site)?.has(site, shift))
}

/// What the repository that shares the records holds of them, which tells the live shifts another
/// clone started; nothing where no repository shares any.
pub struct Brought(BTreeSet<String>);

impl Brought {
    /// The files the repository that shares the records of `site` tracks.
    ///
    /// # Errors
    /// Git cannot list them.
    pub fn to(site: &Site) -> Result<Self, String> {
        if !site.keeps_shifts() || !crate::archive::may_share(site) {
            return Ok(Self(BTreeSet::new()));
        }
        let repo = Repo::of(site.workspace());
        if !repo.shared() {
            return Ok(Self(BTreeSet::new()));
        }
        sharing::tracked(&repo).map(Self)
    }

    /// Whether it brought `shift`: it tracks the punch list, and nothing a Start writes stands
    /// beside it but what the repository brought too. Any other file of the runtime folder proves
    /// nothing: a command that only looks at a shift may leave one there.
    #[must_use]
    pub fn has(&self, site: &Site, shift: &str) -> bool {
        let own = site.for_shift(shift);
        let brought = |key: &str| {
            own.layout()
                .relative(key, "")
                .is_some_and(|rel| self.0.contains(&rel))
        };
        let started = WRITTEN_BY_START
            .iter()
            .any(|key| own.path(key).is_some_and(|file| is_plain_file(&file)) && !brought(key));
        brought("punch-list") && !started
    }
}

/// Why the shift `shift`, started in another clone, is not gone on with.
#[must_use]
pub fn started_elsewhere(shift: &str) -> String {
    format!("{shift} was started in another clone of this project and came with a pull, so it goes on only there")
}

/// What a person does instead of going on with a shift another clone started.
pub const INSTEAD: &str =
    "to work on what it leaves open, write a plan of your own for it and start that plan";

/// How shift folders are named: `date`, `shift`, `name` or `date-name`; `name` unless the rules
/// say.
#[must_use]
pub fn layout(site: &Site) -> String {
    let v = in_force(site)
        .and_then(|r| r.get_in("shifts", "layout"))
        .unwrap_or_default();
    nightshift_domain::archive::folder_layout(&v).to_owned()
}

/// The shifts folder, refused when it is a link.
fn plain_root(site: &Site) -> io::Result<PathBuf> {
    let root = root(site);
    if fs::symlink_metadata(&root).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::other(format!("{} is a symlink", root.display())));
    }
    Ok(root)
}

/// The code of its own that ends a shift's folder where Git shares anything a shift opens with.
fn tag(site: &Site) -> String {
    let shared = ["punch-list", "receipts"]
        .iter()
        .any(|record| crate::archive::site_shares(site, record));
    if shared {
        crate::archive::share_tag()
    } else {
        String::new()
    }
}

/// The folder a plan named `name` moves into when it starts on `date`: the name its layout gives,
/// or with `-shift-2`, `-shift-3` and so on the first one no shift holds yet. Nothing is created.
///
/// # Errors
/// The shifts folder is a link.
pub fn destination(site: &Site, date: &str, name: &str) -> io::Result<PathBuf> {
    let root = plain_root(site)?;
    let mut base = nightshift_domain::archive::named_base(&layout(site), date, "unknown", name);
    let tag = tag(site);
    if !tag.is_empty() {
        base = format!("{base}-{tag}");
    }
    let mut dir = root.join(&base);
    let mut n = 1;
    while fs::symlink_metadata(&dir).is_ok() {
        n += 1;
        dir = root.join(format!("{base}-shift-{n}"));
    }
    Ok(dir)
}
