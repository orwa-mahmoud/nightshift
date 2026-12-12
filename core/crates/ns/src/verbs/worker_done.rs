//! `ns worker-done` and `ns custom-done`: record how a background worker ended. The launcher's
//! trampoline calls them once the worker exits, with the worker's status.

use std::path::{Path, PathBuf};

use nightshift_infra::site::Site;
use nightshift_infra::worker::{custom_done, record_end, Custom};

fn status(text: Option<&String>) -> i32 {
    text.and_then(|s| s.parse().ok()).unwrap_or(1)
}

fn end(result: &str, rc: i32) -> u8 {
    if let Err(e) = record_end(Path::new(result), rc) {
        eprintln!("worker-done: {result} was not written: {e}");
        return 1;
    }
    0
}

/// `ns worker-done <result> <status>`.
pub fn run(args: &[String]) -> u8 {
    let Some(result) = args.first() else {
        eprintln!("worker-done: usage: ns worker-done <result> <status>");
        return 2;
    };
    end(result, status(args.get(1)))
}

/// `ns custom-done <result> <state-folder> <parent> <helper> <worker> <log> <format> <input>
/// <output> <status>`.
pub fn run_custom(args: &[String]) -> u8 {
    let [result, ns, parent, helper, worker, log, format, input, output, rc] = args else {
        eprintln!("custom-done: usage: ns custom-done <result> <state-folder> <parent> <helper> <worker> <log> <format> <input> <output> <status>");
        return 2;
    };
    let rc = status(Some(rc));
    let workspace = PathBuf::from(ns)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    match Site::open(&workspace, Some(helper.clone())) {
        Ok(site) => {
            let custom = Custom {
                name: worker.clone(),
                format: format.clone(),
                input: input.clone(),
                output: output.clone(),
                ..Custom::default()
            };
            custom_done(&site, parent, &custom, Path::new(log), rc);
        }
        Err(e) => eprintln!(
            "custom-done: the site at {} did not open: {e}",
            workspace.display()
        ),
    }
    end(result, rc)
}
