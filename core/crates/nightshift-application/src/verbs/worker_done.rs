//! `ns worker-done` and `ns custom-done`: record how a background worker ended. The launcher's
//! trampoline calls them once the worker exits, with the worker's status.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::crew::agents;
use crate::crew::worker::{self, custom_done, record_end, Custom};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::shift_end;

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

/// After a background worker exits: its usage recorded where its host can read the stream, and
/// an agent whose worker exited cleanly, and that has not ended, clocked out to its parent. A
/// shift left with nothing open and no closing record missing, by a worker that meets no clock-out
/// gate, is ended too. `nonce` is the lease the worker was started under; empty from a launch that
/// did not pass it.
fn after_worker(workspace: &str, run: &str, rc: i32, nonce: &str) {
    let named = (!run.is_empty()).then(|| run.to_owned());
    let site = match Site::open(Path::new(workspace), named) {
        Ok(site) => site,
        Err(e) => {
            eprintln!("worker-done: the site at {workspace} did not open: {e}");
            return;
        }
    };
    agents::wait_for_start(&site);
    let agent = rc == 0 && !run.is_empty() && site.layout().agent_field(run, "parent").is_some();
    let ended = site.path("ended").is_some_and(|e| is_plain_file(&e));
    if agent && !ended {
        // The agent's ending records the worker's usage before it closes the agent.
        if !shift_end::end(&site, "its process finished") {
            eprintln!(
                "worker-done: {} was not clocked out",
                nightshift_domain::agent_line::words(run)
            );
        }
        return;
    }
    crate::host::host_adapter::worker_usage_record(&site);
    if rc == 0 && !ended {
        crate::watchman::worker_ended(&site, nonce);
    }
    say_why(&site, rc);
}

/// Says in the shift log why a worker that failed left its item. One told to stop was told why; one
/// that failed says it in its own last words.
fn say_why(site: &Site, rc: i32) {
    if rc == 0 || site.path("stop").is_some_and(|s| s.is_there()) {
        return;
    }
    let words = site
        .path("worker-output")
        .map_or_default(|log| agents::last_words_from(&log, worker::output_from(site)));
    let (why, said) = agents::leaving(rc, &words);
    agents::left(site, why, said);
}

/// `ns worker-done <result> <status> [<workspace> <shift> [<lease nonce>]]`.
pub fn run(args: &[String]) -> u8 {
    let Some(result) = args.first() else {
        eprintln!(
            "worker-done: usage: ns worker-done <result> <status> [<workspace> <shift> [<lease nonce>]]"
        );
        return 2;
    };
    let rc = status(args.get(1));
    if let Some(workspace) = args.get(2) {
        after_worker(
            workspace,
            args.get(3).map_or("", String::as_str),
            rc,
            args.get(4).map_or("", String::as_str),
        );
    }
    end(result, rc)
}

/// `ns custom-done <result> <state-folder> <parent> <agent> <worker> <log> <format> <input>
/// <output> <status>`.
pub fn run_custom(args: &[String]) -> u8 {
    let [result, ns, parent, agent, worker, log, format, input, output, rc] = args else {
        eprintln!("custom-done: usage: ns custom-done <result> <state-folder> <shift> <agent> <custom agent> <log> <format> <input> <output> <status>");
        return 2;
    };
    let rc = status(Some(rc));
    let workspace = PathBuf::from(ns).parent().map_or_default(Path::to_path_buf);
    match Site::open(&workspace, Some(agent.clone())) {
        Ok(site) => {
            agents::wait_for_start(&site);
            let custom = Custom {
                name: worker.clone(),
                format: format.clone(),
                input: input.clone(),
                output: output.clone(),
                ..Custom::default()
            };
            custom_done(&site, parent, &custom, Path::new(log), rc);
            say_why(&site, rc);
        }
        Err(e) => eprintln!(
            "custom-done: the site at {} did not open: {e}",
            workspace.display()
        ),
    }
    end(result, rc)
}
