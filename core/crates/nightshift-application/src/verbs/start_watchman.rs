//! `ns start-watchman`: launch this host's watchman in the background and confirm it armed.
//! Exit 0 armed, a live watchman already watches the site or the owner turned it off, 1 usage or
//! resolve, 2 did not arm.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nightshift_infra::site::Site;
use nightshift_infra::watchman_start::{holder, live_for_project, state_dir_owner};
use nightshift_infra::{clock, hosts, process, workspace};

const USAGE: &str = include_str!("../../usage/start-watchman.txt");

/// What opens each of this verb's own lines.
const SAYS: &str = "start-watchman: ";

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("start-watchman: {message}");
    code
}

/// This copy's plugin folder.
fn plugin_root() -> PathBuf {
    nightshift_infra::plugin::root().unwrap_or_default()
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

/// Why the watchman did not arm, in one line, from everything a failed `ns start-watchman` said:
/// its refusal, else its own message with the last line the watchman wrote.
pub(crate) fn why_not_armed(said: &str) -> String {
    let refusal = said
        .lines()
        .find_map(|line| line.strip_prefix("refuse ")?.split_once(' '));
    if let Some((_topic, why)) = refusal {
        return why.to_owned();
    }
    let own = |line: &&str| line.starts_with(SAYS);
    let why = said
        .lines()
        .find(own)
        .map_or("ns start-watchman gave no reason", |line| {
            line.trim_start_matches(SAYS)
        });
    match said
        .lines()
        .rfind(|line| !own(line) && !line.trim().is_empty())
    {
        Some(last) => format!("{why}: {}", last.trim()),
        None => why.to_owned(),
    }
}

/// Whether the owner turned the watchman off for this shift: `watchMinutes` is 0.
pub(crate) fn turned_off(site: &Site) -> bool {
    nightshift_infra::shift_end::rule(site, "watchMinutes", "NIGHTSHIFT_WATCH").parse::<u64>()
        == Ok(0)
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
        return fail(&super::unknown_host(), 1);
    }
    let root = plugin_root();
    let owner = hosts::installing_host(&root);
    if owner != "any" && owner != host {
        print!("{}", hosts::ownership_refusal(&root, &host));
        return 2;
    }
    let Ok(ws) = workspace::workspace_root(&state_dir_owner(Path::new(&project))) else {
        return fail(&format!("invalid .nightshift-link at {project}"), 1);
    };
    if !ws.join(nightshift_domain::layout::STATE_FOLDER).is_dir() {
        return fail(&format!("no .nightshift at {}", ws.display()), 1);
    }
    let Some(core) = nightshift_infra::plugin::core_exe(&root) else {
        return fail(
            &format!("the Nightshift core is not installed in {}", root.display()),
            1,
        );
    };
    let Ok(site) = Site::open(&ws, super::named_shift()) else {
        return fail(&format!("no .nightshift at {}", ws.display()), 1);
    };
    let mut run = String::new();
    if site.keeps_shifts() {
        let Some(r) = site.selected_shift() else {
            let runs = nightshift_domain::layout::shifts(site.state())
                .iter()
                .fold(String::new(), |s, r| s + r + " ");
            return fail(
                &format!("several shifts and none named - set NIGHTSHIFT_SHIFT to one of: {runs}"),
                1,
            );
        };
        run = r;
    }
    if turned_off(&site) && !extra.iter().any(|a| a == "--interval") {
        println!(
            "watchman off: watchMinutes is 0 in {}, so nothing revives this shift's worker",
            site.name("rules")
        );
        return 0;
    }
    launch(&site, &core, &host, &run, &extra)
}

fn launch(site: &Site, program: &Path, host: &str, run: &str, extra: &[String]) -> u8 {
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
        program.display().to_string(),
        "watchman".to_owned(),
        "--host".to_owned(),
        host.to_owned(),
        "--project".to_owned(),
        ws.display().to_string(),
    ];
    if !run.is_empty() {
        argv.extend(["--shift".to_owned(), run.to_owned()]);
    }
    argv.extend(extra.iter().cloned());
    // The watchman is told its host by name; a worker it revives may run on another one.
    std::env::remove_var(hosts::HOST_ENV);
    let dir = std::env::current_dir().unwrap_or_else(|_| ws.to_path_buf());
    let mut child = match process::detach(&dir, Some(&output), &argv, &[]) {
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
    if !id
        .parse()
        .is_ok_and(|n| process::signal(n, process::Signal::Term))
    {
        eprintln!("start-watchman: the watchman {id} was not stopped");
    }
    did_not_arm(
        "the watchman did not arm within 15 seconds and was stopped",
        &output,
        output_from,
    )
}
