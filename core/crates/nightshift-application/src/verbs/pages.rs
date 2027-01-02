//! `ns pages`: rebuild the pages built from the records: the history table, the names and links of
//! each plan's and shift's items with its home page, each filed shift's home page, each shift's
//! receipts index and decisions page, the project's decisions index, and the database pictures of
//! filed shifts.

use crate::checkout::shared_shift;
use crate::filing::archive;
use crate::planning::drafts;
use crate::planning::plans;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::receipt::receipts_index::{redraw_filed, restate_filed, write_index};
use crate::record::decision_pages;
use crate::record::history::{filed_indexes, history_table};
use crate::record::snags;
use crate::shift::punch_file;
use crate::shift::shifts;
use crate::system::fs::OnDisk as _;

const USAGE: &str = include_str!("../../usage/pages.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("{message}");
    code
}

pub fn run(args: &[String]) -> u8 {
    let mut project = super::host_project();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                let Some(value) = args.get(i + 1) else {
                    return fail("pages: --project needs a value", 1);
                };
                project = value.into();
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("pages: unknown argument: {other}"), 1),
        }
    }
    let workspace = match workspace_root(&project) {
        Ok(root) => root,
        Err(e) => return fail(&format!("pages: {e}"), 1),
    };
    let site = match Site::open(&workspace, super::named_shift()) {
        Ok(site) => site,
        Err(e) => return fail(&format!("pages: the layout table cannot be read: {e}"), 1),
    };
    let Some(root) = archive::root(&site) else {
        return fail(&format!("pages: {}", archive::root_outside(&site)), 2);
    };
    let mut ok = report(history_table(&root).map_err(|e| e.to_string()));
    for index in filed_indexes(&root) {
        if let Some(receipts) = index.parent() {
            redraw_filed(receipts);
        }
    }
    ok &= report(filed_homes(&site, &root));
    for plan in plans::waiting(&site) {
        ok &= tidied(&plan.list(&site));
    }
    let own = shifts::names(&site)
        .into_iter()
        .filter(|name| !shifts::left_behind(&site, name));
    for run in own {
        let one = site.for_shift(&run);
        if let Err(why) = crate::shift::list_history::note(&one) {
            eprintln!("pages: the punch list was not noted: {why}");
        }
        ok &= one.path("punch-list").is_none_or(|list| tidied(&list));
        // The clone that worked a shift last draws its receipts index, from what only it has.
        let index = if shared_shift::comes_from_others(&one) {
            Ok(())
        } else {
            write_index(&one, false).map_err(|e| e.to_string())
        };
        let built = index
            .and_then(|()| decision_pages::shift_page(&one))
            .and_then(|()| snags::draw(&one));
        ok &= report(built);
    }
    ok &= report(decision_pages::pages(&site));
    ok &= report(drafts::build(&site));
    u8::from(!ok)
}

/// Gives the items of the list at `list`, which somebody may have edited by hand, their files' names
/// and the links between them. A list with a part that cannot be read stays as it is, and is named.
fn tidied(list: &std::path::Path) -> bool {
    let done = match punch_file::unread(list) {
        Some(damage) => Err(format!("{}; {}", damage.why, damage.repair)),
        None => punch_file::tidy(list).map_err(|e| e.to_string()),
    };
    report(done.map_err(|why| format!("{}: {why}", list.display())))
}

/// Bring each filed shift's home page, and the states in its receipts index, up to date with its
/// list.
fn filed_homes(site: &Site, root: &std::path::Path) -> Result<(), String> {
    let folders = crate::filing::filed_shift::folders(root).map_err(|e| e.to_string())?;
    for dir in folders {
        let Some(list) = crate::filing::filed_shift::in_folder(site.table(), &dir, "punch-list")
            .filter(|path| path.holds_file())
        else {
            continue;
        };
        punch_file::home(&list).map_err(|e| format!("{}: {e}", list.display()))?;
        if let Some(receipts) =
            crate::filing::filed_shift::in_folder(site.table(), &dir, "receipts")
        {
            restate_filed(&receipts, &punch_file::shown(&list))
                .map_err(|e| format!("{}: {e}", receipts.display()))?;
        }
    }
    Ok(())
}

/// Report a failed page and say whether the step succeeded.
fn report(result: Result<(), String>) -> bool {
    match result {
        Ok(()) => true,
        Err(why) => {
            eprintln!("pages: {why}");
            false
        }
    }
}
