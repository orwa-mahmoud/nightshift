//! `ns start-watchman`: launch this host's watchman in the background and confirm it armed.
//! Exit 0 armed or a live watchman already watches the site, 1 usage or resolve, 2 did not arm.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nightshift_infra::site::Site;
use nightshift_infra::watchman_start::{holder, live_for_project, state_dir_owner};
use nightshift_infra::{clock, hosts, process, workspace};

const USAGE: &str = include_str!("../../usage/start-watchman.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("start-watchman: {message}");
    code
}

/// This copy's plugin folder.
fn plugin_root() -> PathBuf {
    nightshift_infra::plugin::root().unwrap_or_default()
}

/// The refusal a copy installed for another host prints.
fn ownership_refuse(root: &Path, host: &str) {
    let owner = hosts::installing_host(root);
    let shown = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    println!(
        "refuse ownership this copy was installed for {owner} ({}); this session is {host}",
        shown.display()
    );
    if host == "unknown" {
        println!("repair Run this from a checkout, or from the copy installed for the host this session is. Set NIGHTSHIFT_HOST to match the installed copy if the host is not detected.");
    } else {
        println!(
            "repair Use the copy installed for {host}, under the user profile's {} directory.",
            hosts::field(host, "PLUGIN_DIR").unwrap_or_default()
        );
    }
}

/// What the watchman said since this launch, quoted in a refusal.
fn did_not_arm(message: &str, output: &Path, from: usize) -> u8 {
    eprintln!("start-watchman: {message}");
    for line in fs::read_to_string(output)
        .unwrap_or_default()
        .lines()
        .skip(from)
    {
        eprintln!("{line}");
    }
    eprintln!("start-watchman: the full output is in {}", output.display());
    2
}

/// `ns start-watchman --project DIR --host HOST [-- WATCHMAN-ARGS...]`.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut host, mut extra) = (String::new(), String::new(), Vec::new());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--host") => {
                let Some(v) = args.get(i + 1) else {
                    return fail(&format!("{a} needs a value"), 1);
                };
                if a == "--project" {
                    v.clone_into(&mut project);
                } else {
                    v.clone_into(&mut host);
                }
                i += 2;
            }
            "--" => {
                extra = args[i + 1..].to_vec();
                break;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}"), 1),
        }
    }
    if project.is_empty() {
        return fail("--project is required", 1);
    }
    if !hosts::known(&host) {
        let names = hosts::names()
            .iter()
            .fold(String::new(), |s, n| s + n + " ");
        return fail(&format!("--host must name a host in hosts/: {names}"), 1);
    }
    let root = plugin_root();
    let owner = hosts::installing_host(&root);
    if owner != "any" && owner != host {
        ownership_refuse(&root, &host);
        return 2;
    }
    let Ok(ws) = workspace::workspace_root(&state_dir_owner(Path::new(&project))) else {
        return fail(&format!("invalid .nightshift-link at {project}"), 1);
    };
    if !ws.join(".nightshift").is_dir() {
        return fail(&format!("no .nightshift at {}", ws.display()), 1);
    }
    let script = root.join("runtime").join(&host).join("watchman.sh");
    if !script.is_file() {
        return fail(&format!("no {host} watchman in this plugin"), 1);
    }
    let Ok(site) = Site::open(&ws, super::named_run()) else {
        return fail(&format!("no .nightshift at {}", ws.display()), 1);
    };
    let mut run = String::new();
    if site.keeps_runs() {
        let Some(r) = site.selected_run() else {
            let runs = nightshift_domain::layout::runs(site.state())
                .iter()
                .fold(String::new(), |s, r| s + r + " ");
            return fail(
                &format!("several runs and none named - set NIGHTSHIFT_RUN to one of: {runs}"),
                1,
            );
        };
        run = r;
    }
    launch(&site, &script, &host, &run, &extra)
}

fn launch(site: &Site, script: &Path, host: &str, run: &str, extra: &[String]) -> u8 {
    let (Some(pidfile), Some(log), Some(output)) = (
        site.path("watchman"),
        site.path("shift-log"),
        site.path("watchman-log"),
    ) else {
        return fail("this layout keeps no watchman files", 1);
    };
    let ws = site.workspace();
    if let Some(pid) = holder(&pidfile).or_else(|| live_for_project(ws, run)) {
        println!("watchman already watching (pid {pid})");
        return 0;
    }
    for dir in [output.parent(), log.parent()].into_iter().flatten() {
        if let Err(e) = fs::create_dir_all(dir) {
            return fail(&format!("{} was not created: {e}", dir.display()), 2);
        }
    }
    let log_from = fs::metadata(&log).map_or(0, |m| m.len());
    let line = format!(
        "{} · start-watchman: launching the {host} watchman for {}\n",
        clock::local_now(clock::Precision::Second),
        ws.display()
    );
    let appended = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&output)
        .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
    if let Err(e) = appended {
        return fail(&format!("{} was not written: {e}", output.display()), 2);
    }
    let output_from = fs::read_to_string(&output).map_or(0, |t| t.lines().count());
    let mut argv = vec![
        script.display().to_string(),
        "--project".to_owned(),
        ws.display().to_string(),
    ];
    if !run.is_empty() {
        argv.extend(["--run".to_owned(), run.to_owned()]);
    }
    argv.extend(extra.iter().cloned());
    let dir = std::env::current_dir().unwrap_or_else(|_| ws.to_path_buf());
    let mut child = match process::detach(&dir, &output, &argv) {
        Ok(c) => c,
        Err(e) => {
            return did_not_arm(
                &format!("the watchman could not be started: {e}"),
                &output,
                output_from,
            )
        }
    };
    let id = child.id().to_string();
    for _ in 0..150 {
        let named = nightshift_infra::control::pidfile(&pidfile).is_some_and(|[pid, ..]| pid == id);
        if named && nightshift_infra::watchman_start::armed_since(&log, log_from) {
            println!("watchman started (pid {id})");
            return 0;
        }
        if let Ok(Some(status)) = child.try_wait() {
            let code = status
                .code()
                .map_or_else(|| "signal".to_owned(), |c| c.to_string());
            return did_not_arm(
                &format!("the watchman exited before it armed (status {code})"),
                &output,
                output_from,
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if let Err(e) = std::process::Command::new("kill").arg(&id).status() {
        eprintln!("start-watchman: the watchman {id} was not stopped: {e}");
    }
    did_not_arm(
        "the watchman did not arm within 15 seconds and was stopped",
        &output,
        output_from,
    )
}
