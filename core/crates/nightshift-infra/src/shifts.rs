//! The live shifts under `shifts/`: their names, how a shift's folder is named by `shifts.layout`
//! from the date, the shift and its name, and the folder a plan's own folder moves into at Start,
//! tagged on a site that shares its receipts so teammates' shifts never meet.

use std::fs;
use std::io;
use std::path::PathBuf;

use crate::decisions::ParkNotice;
use crate::rules_loader::{load, Strictness};
use crate::site::Site;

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

/// How shift folders are named: `date`, `shift`, `name` or `date-name`; `name` unless the rules
/// say.
#[must_use]
pub fn layout(site: &Site) -> String {
    let v = site
        .path("rules")
        .filter(|r| r.is_file())
        .and_then(|_| load(site, Strictness::Lenient, &ParkNotice).ok())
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

fn tag(site: &Site) -> String {
    if crate::archive::site_shares(site, "receipts") {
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

/// Claim a shift folder for the shift `id` named `name` on `date`, and return it.
///
/// # Errors
/// The shifts folder is a link, or the folder could not be made.
pub fn claim(site: &Site, date: &str, id: &str, name: &str) -> io::Result<PathBuf> {
    let root = plain_root(site)?;
    fs::create_dir_all(&root)?;
    let id = if id.is_empty() { "unknown" } else { id };
    let dir = crate::archive::named_dir(&root, &layout(site), date, id, name, &tag(site))?;
    if fs::symlink_metadata(&dir).is_err() {
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(".shift-id"), format!("{id}\n"))?;
    }
    Ok(dir)
}
