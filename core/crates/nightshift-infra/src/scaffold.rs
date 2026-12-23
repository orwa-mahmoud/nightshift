//! Copying the state templates into a workspace, never over an existing file. A name already
//! taken is the owner's, whatever it holds, so running this twice is safe and makes it a repair.

use std::fs;

use nightshift_domain::plan::owner_template;

use crate::shifts;
use crate::site::Site;

macro_rules! template {
    ($file:literal) => {
        include_str!(concat!(
            "../../../../plugins/nightshift/skills/nightshift/references/templates/",
            $file
        ))
    };
}

/// Each key scaffold writes, and the shipped template it is copied from.
pub const TEMPLATES: [(&str, &str, &str); 10] = [
    ("punch-list", "punch-list.md", template!("punch-list.md")),
    ("parking-lot", "parking-lot.md", template!("parking-lot.md")),
    ("snag-log", "snag-log.md", template!("snag-log.md")),
    (
        "drafting-table",
        "drafting-table.md",
        template!("drafting-table.md"),
    ),
    ("work-orders", "work-orders.md", template!("work-orders.md")),
    (
        "opportunity-map",
        "opportunity-map.md",
        template!("opportunity-map.md"),
    ),
    (
        "product-research",
        "product-research.md",
        template!("product-research.md"),
    ),
    ("plan-record", "plan-record.md", template!("plan-record.md")),
    ("gitignore", "gitignore.txt", template!("gitignore.txt")),
    (
        "gitattributes",
        "gitattributes.txt",
        template!("gitattributes.txt"),
    ),
];

/// The rules file a new project starts with.
pub const RULES_TEMPLATE: &str =
    include_str!("../../../../plugins/nightshift/config/nightshift-rules-template.json");

/// What every shift uses, the drafting table shared by them all.
pub const DEFAULT: [&str; 4] = ["punch-list", "parking-lot", "snag-log", "drafting-table"];

/// Why scaffolding stopped: the exit status and the message.
pub type Refusal = (u8, String);

/// One file's outcome: `wrote <rel>` or `kept <rel>`.
pub type Line = String;

/// The site a per-shift file lands in: the shift named or the only one. A shift's folder is made by
/// what gives it work, a plan that starts or a caller that names it, never by a file on its own.
///
/// # Errors
/// The caller named no shift folder, named one another clone started, or named none where there is
/// no single one.
fn own_shift(site: &Site) -> Result<Site, Refusal> {
    if let Some(run) = selected_here(site) {
        return Ok(site.for_shift(&run));
    }
    let runs = started_here(site);
    let why = if let Some(named) = named() {
        site.selected_shift().map_or_else(
            || format!("NIGHTSHIFT_SHIFT cannot name a shift: {named}"),
            |s| shifts::started_elsewhere(&s),
        )
    } else if runs.is_empty() {
        "there are no shifts yet - set NIGHTSHIFT_SHIFT to the name of the new one".to_owned()
    } else {
        format!(
            "there are several shifts - set NIGHTSHIFT_SHIFT to one of: {}",
            runs.join(" ")
        )
    };
    Err((2, format!("scaffold: {why}")))
}

/// The shift named or the only one, unless another clone started it.
fn selected_here(site: &Site) -> Option<String> {
    site.selected_shift()
        .filter(|s| named().is_some() || !shifts::left_behind(site, s))
        .filter(|s| !shifts::from_another_clone(site, s))
}

/// The shifts a person planned in this clone: none that a pull brought.
fn started_here(site: &Site) -> Vec<String> {
    let mut all = site.planned_shifts();
    all.retain(|s| !shifts::left_behind(site, s) && !shifts::from_another_clone(site, s));
    all
}

/// The shift the caller names, when it names one.
fn named() -> Option<String> {
    std::env::var("NIGHTSHIFT_SHIFT")
        .ok()
        .filter(|n| !n.is_empty())
}

/// Whether this layout keeps `key` in each shift's own folder.
fn is_per_shift(site: &Site, key: &str) -> bool {
    site.table()
        .path_at(nightshift_domain::layout::layout_version(site.state()), key)
        .is_some_and(nightshift_domain::layout::is_per_shift)
}

/// What is written when no file is named: what every shift uses, and while the project has no
/// shift yet only what its shifts share.
fn unnamed(site: &Site) -> Vec<String> {
    let none_yet =
        named().is_none() && selected_here(site).is_none() && started_here(site).is_empty();
    DEFAULT
        .iter()
        .filter(|key| !(none_yet && is_per_shift(site, key)))
        .map(|key| (*key).to_owned())
        .collect()
}

fn write(site: &Site, key: &str, body: Option<&str>) -> Result<Line, Refusal> {
    let mut site = site.clone();
    let workspace = crate::archive::written_home(&site, "punch-list");
    let records = crate::archive::written_records(&site, &workspace);
    let mut home = records.clone();
    if is_per_shift(&site, key) {
        site = own_shift(&site)?;
        if let Some(run) = site.selected_shift() {
            let rel = nightshift_domain::layout::shift_dir(site.state(), &run)
                .unwrap_or_else(|| format!("{}/{run}", nightshift_domain::layout::SHIFTS_FOLDER));
            home = format!("{home}/{rel}");
        }
    }
    let (Some(dest), Some(rel)) = (site.path(key), site.layout().relative(key, "")) else {
        return Ok(String::new());
    };
    if fs::symlink_metadata(&dest).is_ok() {
        return Ok(format!("kept {rel}"));
    }
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)
            .map_err(|_| (2, format!("scaffold: cannot create {}", dir.display())))?;
    }
    let text = match body {
        Some(template) => owner_template(template, &workspace, &records, Some(&home)),
        None => "# Shift Log\n".to_owned(),
    };
    if fs::write(&dest, text).is_err() {
        if let Err(e) = fs::remove_file(&dest) {
            if e.kind() != std::io::ErrorKind::NotFound {
                eprintln!("scaffold: {} was not removed: {e}", dest.display());
            }
        }
        return Err((2, format!("scaffold: cannot write {}", dest.display())));
    }
    Ok(format!("wrote {rel}"))
}

/// Whether the file `key` names is there already, so scaffolding keeps it and reads nothing to
/// write it.
fn kept(site: &Site, key: &str) -> bool {
    site.path(key)
        .is_some_and(|dest| fs::symlink_metadata(dest).is_ok())
}

/// Make the folder of the shift's runtime files, for the shift a new punch list is in.
fn make_runtime_folder(site: &Site) {
    let Some(armed) = site.path("armed") else {
        return;
    };
    let folder = armed.parent().unwrap_or(&armed);
    if let Err(e) = fs::create_dir_all(folder) {
        eprintln!("scaffold: {} was not created: {e}", folder.display());
    }
}

/// Write the named keys, or with none named what every shift uses, and note the project on the
/// person's list. Returns one line per file.
///
/// # Errors
/// A file or folder could not be written, or a per-shift file has no shift to live in.
pub fn scaffold(site: &Site, keys: &[String]) -> Result<Vec<Line>, Refusal> {
    let asked = !keys.is_empty();
    let keys = if asked { keys.to_vec() } else { unnamed(site) };
    let mut lines = Vec::new();
    for key in &keys {
        let template = TEMPLATES
            .iter()
            .find(|(k, _, _)| k == key)
            .map(|(_, _, t)| *t)
            .ok_or_else(|| (2, format!("scaffold: no template for {key}")))?;
        if key == "punch-list" && !kept(site, key) {
            // A shift's punch list carries the plan contract in use, as a new plan does.
            let (_, contract) = crate::plan_choice::contract(site, None)
                .map_err(|why| (2, format!("scaffold: {why}")))?;
            let filled = nightshift_domain::plan::with_contract(template, &contract);
            lines.push(write(site, key, Some(&filled))?);
        } else {
            lines.push(write(site, key, Some(template))?);
        }
    }
    let of_a_shift = keys.iter().any(|k| k == "punch-list");
    if of_a_shift {
        lines.push(write(site, "shift-log", None)?);
        make_runtime_folder(site);
    }
    if !asked || of_a_shift {
        if let Err(e) = crate::projects::remember(site.workspace()) {
            eprintln!("{e}");
        }
    }
    lines.retain(|l| !l.is_empty());
    Ok(lines)
}

/// Write the rules file from the shipped template when the project has none; whether it was written.
///
/// # Errors
/// The file cannot be written.
pub fn rules(site: &Site) -> Result<bool, String> {
    let file = site.path("rules").ok_or("the layout keeps no rules file")?;
    if fs::symlink_metadata(&file).is_ok() {
        return Ok(false);
    }
    crate::write::replace(&file, RULES_TEMPLATE).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(true)
}
