//! The live shifts under `shifts/`: their names, whether a start goes on with one and keeps its
//! rules, how a shift's folder is named by `shifts.layout` from the date, the shift and its name,
//! and the folder a plan's own folder moves into at Start, tagged on a site that shares its shifts
//! so teammates' never meet.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use crate::project::site::Site;
use crate::rules::rules_loader::in_force;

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
            .filter(|e| e.path().holds_folder())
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
    crate::planning::plan_record::start_recorded(site, name)
        || crate::shift::fence::site_paused(site)
        || crate::host::usage::mark_count(site) > 0
}

/// Whether a start keeps the rules of the shift `name` of `site` as they are: it goes on with a
/// shift that has a rules file of its own at `own`.
#[must_use]
pub fn keeps_its_rules(site: &Site, name: &str, own: &Path) -> bool {
    goes_on(site, name) && own.is_named()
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
    crate::filing::shift_folder::entries(own).is_ok_and(|files| {
        !files.is_empty() && files.iter().all(|file| own.join(file).starts_with(runtime))
    })
}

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
    if root.is_link() {
        return Err(io::Error::other(format!("{} is a symlink", root.display())));
    }
    Ok(root)
}

/// The code of its own that ends a shift's folder where Git shares anything a shift opens with.
fn tag(site: &Site) -> String {
    let shared = ["punch-list", "receipts"]
        .iter()
        .any(|record| crate::filing::archive::site_shares(site, record));
    if shared {
        crate::filing::archive::share_tag()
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
    while dir.is_named() {
        n += 1;
        dir = root.join(format!("{base}-shift-{n}"));
    }
    Ok(dir)
}
