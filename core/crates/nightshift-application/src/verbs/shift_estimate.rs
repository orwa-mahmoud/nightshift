//! `ns shift-estimate`: size a shift from the Time and Tokens of every ticked item's receipt, live
//! and archived. Read-only. Exit 0 printed, 1 usage or resolve.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::shift_estimate::{report, Sample};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::{is_plain_file, is_plain_folder};
use nightshift_infra::workspace::{no_records, records_folder, workspace_root};
use nightshift_infra::{receipt_ledger, receipts};

const USAGE: &str = include_str!("../../usage/shift-estimate.txt");

/// Receipt files that are not an item's: the index, pages, side records and kept originals.
fn item_receipt(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e == "md")
        && !matches!(
            name,
            "README.md" | "previous-report.md" | "shift-map.md" | "architecture.md"
        )
        && !name.starts_with("morning-")
        && !name.starts_with("x-")
        && !nightshift_domain::naming::is_kept_original(name)
}

/// Every item receipt filed under the archive, in byte order of its path. It stands right in a
/// `receipts` folder; what stands in a folder of its own there, such as a review, is about an item.
fn archived(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for e in entries.filter_map(Result::ok) {
            let path = e.path();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                walk(&path, out);
            } else if t.is_file()
                && dir.ends_with("receipts")
                && item_receipt(&e.file_name().to_string_lossy())
            {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort_unstable_by(|a, b| {
        a.as_os_str()
            .as_encoded_bytes()
            .cmp(b.as_os_str().as_encoded_bytes())
    });
    out
}

/// The receipts of a shift's ticked items, those that are there.
fn ticked_receipts(shift: &Site) -> Vec<PathBuf> {
    let dir = receipts::dir(shift);
    receipts::item_names(shift, true)
        .into_iter()
        .map(|name| dir.join(name))
        .filter(|path| is_plain_file(path))
        .collect()
}

fn fail(message: &str) -> u8 {
    eprintln!("shift-estimate: {message}");
    1
}

/// What `ns shift-estimate` was asked: the project, and how many items when it names a number.
fn asked(args: &[String]) -> Result<(PathBuf, Option<i128>), u8> {
    let (mut project, mut items) = (String::new(), String::new());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--items") => {
                let Some(v) = args.get(i + 1) else {
                    return Err(fail(&format!("{a} needs a value")));
                };
                if a == "--project" {
                    v.clone_into(&mut project);
                } else {
                    v.clone_into(&mut items);
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => return Err(fail(&format!("unknown argument: {other}"))),
        }
    }
    if project.is_empty() {
        return Err(fail("--project is required"));
    }
    let is_number = (1..=3).contains(&items.len())
        && !items.starts_with('0')
        && items.bytes().all(|b| b.is_ascii_digit());
    if !items.is_empty() && !is_number {
        return Err(fail("--items takes a whole number from 1 to 999"));
    }
    Ok((project.into(), items.parse().ok()))
}

/// `ns shift-estimate --project DIR [--items N]`.
pub fn run(args: &[String]) -> u8 {
    let (project, count) = match asked(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let ws = match workspace_root(&project) {
        Ok(root) => root,
        Err(e) => return fail(&e.to_string()),
    };
    if !is_plain_folder(&records_folder(&ws)) {
        return fail(&no_records(&ws));
    }
    let site = match Site::open(&ws, super::named_shift()) {
        Ok(s) => s,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}")),
    };
    let live: Vec<PathBuf> = site.each_shift().iter().flat_map(ticked_receipts).collect();
    let filed = site
        .path("archive")
        .filter(|a| is_plain_folder(a))
        .map_or_default(|a| archived(&a));
    let samples: Vec<Sample> = live
        .iter()
        .chain(&filed)
        .map(|p| Sample::of(&receipt_ledger::usage_cells(p)))
        .collect();
    print!("{}", report(&samples, live.len(), filed.len(), count));
    0
}
