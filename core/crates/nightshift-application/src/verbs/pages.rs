//! `ns pages`: rebuild the pages built from the records: the history table, each run's receipts
//! index and decisions page, and the project's decisions index.

use nightshift_infra::archive;
use nightshift_infra::decision_pages;
use nightshift_infra::history::history_table;
use nightshift_infra::receipts_index::write_index;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/pages.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("{message}");
    code
}

pub fn run(args: &[String]) -> u8 {
    let mut project = super::project_from(&[
        "CLAUDE_PROJECT_DIR",
        "CODEX_PROJECT_DIR",
        "CURSOR_PROJECT_DIR",
    ]);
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
    let Ok(workspace) = workspace_root(&project) else {
        return fail(
            "pages: invalid .nightshift-link - Nightshift will not guess a workspace",
            1,
        );
    };
    let Ok(site) = Site::open(&workspace, super::named_run()) else {
        return fail(
            "pages: invalid .nightshift-link - Nightshift will not guess a workspace",
            1,
        );
    };
    let Some(root) = archive::root(&site) else {
        return fail(
            "pages: archive.root must name a directory inside .nightshift/",
            2,
        );
    };
    let mut ok = report(history_table(&root).map_err(|e| e.to_string()));
    for run in runs(&site) {
        let one = site.for_run(&run);
        let built = write_index(&one, false)
            .map_err(|e| e.to_string())
            .and_then(|()| decision_pages::run_page(&one));
        ok &= report(built);
    }
    ok &= report(decision_pages::build(&site));
    u8::from(!ok)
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

/// Every run folder, in the order the shell's glob lists them.
fn runs(site: &Site) -> Vec<String> {
    let dir = site.state().root().join("runs");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|e| {
            e.filter_map(Result::ok)
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}
