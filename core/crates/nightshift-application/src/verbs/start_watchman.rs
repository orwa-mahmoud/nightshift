//! `ns start-watchman`: launch this host's watchman in the background and confirm it armed.
//! Exit 0 armed, a live watchman already watches the site or the owner turned it off, 1 usage or
//! resolve, 2 did not arm.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::{Child, Command, Run as _, Stdio};
use std::fmt::{Display, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::crew::worker::{connection, CONNECTION_ENV};
use crate::crew::worker_block;
use crate::host::hosts;
use crate::project::site::Site;
use crate::project::workspace;
use crate::record::record_files;
use crate::record::said::{Said, Value, Words};
use crate::shift::control;
use crate::shift::watchman_start::{holder, live_for_project, penned, turned_off, unseen};
use crate::system::clock;
use crate::system::process;
use nightshift_domain::put;

const USAGE: &str = include_str!("../../usage/start-watchman.txt");

/// What opens each of this verb's own lines.
const SAYS: &str = "start-watchman: ";
/// How often a watchman on its way out is looked at again, a tenth of a second apart.
const STANDS_DOWN_TRIES: u32 = 20;
/// What comes between this verb's reason and the last line the watchman wrote.
const LAST: &str = ": ";

/// Why a watchman did not arm, in a sentence printed for a person and read back by the app: the key
/// a page words it from, and its English around the values it names.
struct Sentence {
    key: &'static str,
    values: &'static [&'static str],
    /// What comes before each value, and what comes after the last one.
    around: &'static [&'static str],
}

const NOT_CREATED: Sentence = Sentence {
    key: "watchNotCreated",
    values: &["path", "error"],
    around: &["", " was not created: ", ""],
};
const NOT_WRITTEN: Sentence = Sentence {
    key: "watchNotWritten",
    values: &["path", "error"],
    around: &["", " was not written: ", ""],
};
const NOT_STARTED: Sentence = Sentence {
    key: "watchNotStarted",
    values: &["error"],
    around: &["the watchman could not be started: ", ""],
};
const EXITED: Sentence = Sentence {
    key: "watchExited",
    values: &["status"],
    around: &["the watchman exited before it armed (status ", ")"],
};
const LATE: Sentence = Sentence {
    key: "watchLate",
    values: &[],
    around: &["the watchman did not arm within 15 seconds and was stopped"],
};
const CORE_MISSING: Sentence = Sentence {
    key: "watchCoreMissing",
    values: &["folder"],
    around: &["the Nightshift core is not installed in ", ""],
};

/// The ones that open with words of their own come first: the others open with a path, and would
/// read any sentence that holds their words.
const SENTENCES: [&Sentence; 6] = [
    &EXITED,
    &LATE,
    &NOT_STARTED,
    &CORE_MISSING,
    &NOT_CREATED,
    &NOT_WRITTEN,
];

impl Sentence {
    fn says(&self, values: &[&dyn Display]) -> String {
        let mut text = self.around[0].to_owned();
        for (value, after) in values.iter().zip(&self.around[1..]) {
            put!(text, "{value}{after}");
        }
        text
    }

    /// What a page words `text` from when it opens with this sentence, and what comes after it.
    fn read<'a>(&self, text: &'a str) -> Option<(Words, &'a str)> {
        let mut rest = text.strip_prefix(self.around[0])?;
        let mut values = Vec::new();
        for (name, after) in self.values.iter().zip(&self.around[1..]) {
            let (value, next) = match *after {
                "" => (rest, ""),
                after => rest.split_once(after)?,
            };
            values.push((*name, Value::Text(value.to_owned())));
            rest = next;
        }
        let key = self.key.to_owned();
        Some((Words { key, values }, rest))
    }
}

/// `why` a watchman did not arm, as [`why_not_armed`] gives it, with what a page words it from: one
/// of the sentences with the last line the watchman wrote, or everything as it was said.
pub(crate) fn not_armed(why: String) -> Said {
    let quoted = |said: &str| ("said", Value::Text(said.to_owned()));
    let words = match SENTENCES.iter().find_map(|sentence| sentence.read(&why)) {
        Some((words, "")) => words,
        Some((words, rest)) => Words {
            key: "watchLastLine".to_owned(),
            values: vec![
                ("why", Value::Words(words)),
                quoted(rest.strip_prefix(LAST).unwrap_or(rest)),
            ],
        },
        None => Words {
            key: "watchQuoted".to_owned(),
            values: vec![quoted(&why)],
        },
    };
    Said { text: why, words }
}

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("start-watchman: {message}");
    code
}

/// This copy's plugin folder.
fn plugin_root() -> PathBuf {
    crate::installed::plugin::root().unwrap_or_default()
}

/// What the watchman said since this launch, quoted in a refusal.
fn did_not_arm(message: &str, output: &Path, from: usize) -> u8 {
    eprintln!("start-watchman: {message}");
    for line in record_files::shown(output).lines().skip(from) {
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
        Some(last) => format!("{why}{LAST}{}", last.trim()),
        None => why.to_owned(),
    }
}

/// Start the watchman of the site's shift on `host` through this copy, and wait until it watches:
/// what `ns start-watchman` answered.
///
/// # Errors
/// Why it did not arm, in one line.
pub(crate) fn arm(site: &Site, host: &str) -> Result<String, String> {
    let exe = crate::system::env::current_exe().map_err(|e| format!("{SAYS}{e}"))?;
    let out = Command::new(exe)
        .args(["start-watchman", "--project"])
        .arg(site.workspace())
        .args(["--host", host])
        .env(
            "NIGHTSHIFT_SHIFT",
            site.selected_shift().unwrap_or_default(),
        )
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{SAYS}{e}"))?;
    let said = crate::system::process::all_it_said(&out);
    if out.status.success() {
        Ok(said.lines().last().unwrap_or_default().to_owned())
    } else {
        Err(why_not_armed(&said))
    }
}

/// What the watchman's environment gains so a worker it revives runs on the connection the shift
/// was started on; nothing when the caller set one, or the shift names none.
fn connection_env(site: &Site, host: &str) -> Result<Vec<(String, String)>, String> {
    let given = crate::system::env::var_os(CONNECTION_ENV).is_some_and(|c| !c.is_empty());
    crate::system::env::remove_var(CONNECTION_ENV);
    match connection(site, host).filter(|_| !given) {
        Some(named) => crate::app::agents::environment_for(host, Some(&named)),
        None => Ok(Vec::new()),
    }
}

/// A watchman of the shift already at work: the one its pid file names, or one that stands down
/// now and has let its pid file go. The second is waited for, so a shift it leaves is not left
/// unwatched.
fn at_work(site: &Site, pidfile: &Path, run: &str) -> Option<String> {
    for _ in 0..STANDS_DOWN_TRIES {
        if let Some(pid) = holder(pidfile) {
            return Some(pid);
        }
        live_for_project(site.workspace(), run)?;
        crate::system::clock::sleep(Duration::from_millis(100));
    }
    live_for_project(site.workspace(), run)
}

/// What a call of `ns start-watchman` names.
struct Call {
    project: String,
    host: String,
    shift: Option<String>,
    /// What the watchman itself is given.
    extra: Vec<String>,
}

/// The call `args` make, or the usage already printed.
fn parse(args: &[String]) -> Result<Call, u8> {
    let mut call = Call {
        project: String::new(),
        host: String::new(),
        shift: super::named_shift(),
        extra: Vec::new(),
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--project" | "--host" | "--shift" => {
                let value = rest
                    .next()
                    .ok_or_else(|| fail(&format!("{arg} needs a value"), 1))?;
                match arg.as_str() {
                    "--project" => value.clone_into(&mut call.project),
                    "--host" => value.clone_into(&mut call.host),
                    _ => call.shift = Some(value.clone()),
                }
            }
            "--" => call.extra = rest.by_ref().cloned().collect(),
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => return Err(fail(&format!("unknown argument: {other}"), 1)),
        }
    }
    Ok(call)
}

/// `ns start-watchman --project DIR --host HOST [--shift NAME] [-- WATCHMAN-ARGS...]`.
pub fn run(args: &[String]) -> u8 {
    let Call {
        project,
        host,
        shift: named,
        extra,
    } = match parse(args) {
        Ok(call) => call,
        Err(code) => return code,
    };
    if project.is_empty() {
        return fail("--project is required", 1);
    }
    if !hosts::known(&host) {
        return fail(&super::unknown_host(&host), 1);
    }
    let root = plugin_root();
    let owner = hosts::installing_host(&root);
    if owner != "any" && owner != host {
        print!("{}", hosts::ownership_refusal(&root, &host));
        return 2;
    }
    let ws = match workspace::workspace_root(&workspace::project_of(Path::new(&project))) {
        Ok(root) => root,
        Err(e) => return fail(&e.to_string(), 1),
    };
    let no_records = || {
        fail(
            &format!("no {} at {}", workspace::records_name(&ws), ws.display()),
            1,
        )
    };
    if !workspace::records_folder(&ws).holds_folder() {
        return no_records();
    }
    let Some(core) = crate::installed::plugin::core_exe(&root) else {
        return fail(&CORE_MISSING.says(&[&root.display()]), 1);
    };
    let Ok(mut site) = Site::open(&ws, named) else {
        return no_records();
    };
    let mut run = String::new();
    if site.keeps_shifts() {
        site = match Site::choose(&ws, site.selected_shift()) {
            Ok(chosen) => chosen,
            Err(why) => return fail(&why, 1),
        };
        run = site.selected_shift().unwrap_or_default();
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

/// Says what a watchman of the pid file cannot do when a sandbox holds it. Whoever started it reads
/// the watchman's own line after this one.
fn warn_penned(pidfile: &Path) {
    let why = penned(pidfile).and_then(|host| hosts::field(&host, "SANDBOXED_WATCHMAN"));
    if let Some(why) = why.filter(|why| !why.is_empty()) {
        println!("warn recovery {why}");
    }
}

/// Stands down a watchman that a sandbox holds, for a start outside one, whose own can bring the
/// shift back. Of several starts at once, one does it before the others look.
fn take_over(site: &Site, pidfile: &Path) {
    if hosts::sandbox().is_some() || penned(pidfile).is_none() {
        return;
    }
    let _held = worker_block::lock(site);
    if penned(pidfile).is_some() && control::stop_watchman(site).is_err() {
        eprintln!("start-watchman: the watchman in the sandbox could not be verified, so it was left to its next wake");
    }
}

/// Waits until the watchman `id` arms, another start holds the pid file, or it exits; then stops a
/// watchman that never armed. Answers with the watchman of that other start, or `None` when `id`
/// watches.
///
/// # Errors
/// The exit code, once why it did not arm is printed.
fn wait_until_armed(
    child: &mut Child,
    id: &str,
    pidfile: &Path,
    log: &Path,
    log_from: u64,
    output: &Path,
    output_from: usize,
) -> Result<Option<String>, u8> {
    for _ in 0..150 {
        let named = control::pidfile(pidfile).is_some_and(|[pid, ..]| pid == id);
        if named && crate::shift::watchman_start::armed_since(log, log_from) {
            return Ok(None);
        }
        if let Ok(Some(status)) = child.try_wait() {
            // Another start came first: its watchman watches the shift.
            if let Some(pid) = holder(pidfile) {
                return Ok(Some(pid));
            }
            let code = status
                .code()
                .map_or_else(|| "signal".to_owned(), |c| c.to_string());
            return Err(did_not_arm(&EXITED.says(&[&code]), output, output_from));
        }
        crate::system::clock::sleep(Duration::from_millis(100));
    }
    if !id
        .parse()
        .is_ok_and(|n| process::signal(n, process::Signal::Term))
    {
        eprintln!("start-watchman: the watchman {id} was not stopped");
    }
    Err(did_not_arm(&LATE.says(&[]), output, output_from))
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
    take_over(site, &pidfile);
    if let Some(pid) = at_work(site, &pidfile, run) {
        warn_penned(&pidfile);
        println!("watchman already watching (pid {pid})");
        return 0;
    }
    if let Some(sentence) = unseen(site) {
        warn_penned(&pidfile);
        println!(
            "watchman already recorded, so no second one was started: {}",
            sentence.text
        );
        return 0;
    }
    for dir in [output.parent(), log.parent()].into_iter().flatten() {
        if let Err(e) = fs::create_dir_all(dir) {
            return fail(&NOT_CREATED.says(&[&dir.display(), &e]), 2);
        }
    }
    let env = match connection_env(site, host) {
        Ok(env) => env,
        Err(why) => return fail(&why, 2),
    };
    let mut env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    if !run.is_empty() {
        // The workers it revives and their hooks read the shift from here.
        env.push(("NIGHTSHIFT_SHIFT", run));
        // Whoever it revives is the Coordinator again.
        env.push((crate::crew::resources::INDEX, "0"));
    }
    let log_from = crate::system::fs::length(&log);
    let line = format!(
        "{} · start-watchman: launching the {host} watchman for {}\n",
        clock::local_now(clock::Precision::Second),
        ws.display()
    );
    if let Err(e) = crate::system::write::append(&output, &line) {
        return fail(&NOT_WRITTEN.says(&[&output.display(), &e]), 2);
    }
    let output_from = record_files::shown(&output).lines().count();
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
    crate::system::env::remove_var(hosts::HOST_ENV);
    let dir = crate::system::env::current_dir().unwrap_or_else(|_| ws.to_path_buf());
    let mut child = match process::detach(&dir, Some(&output), &argv, &env) {
        Ok(c) => c,
        Err(e) => return did_not_arm(&NOT_STARTED.says(&[&e]), &output, output_from),
    };
    let id = child.id().to_string();
    match wait_until_armed(
        &mut child,
        &id,
        &pidfile,
        &log,
        log_from,
        &output,
        output_from,
    ) {
        Ok(None) => {
            warn_penned(&pidfile);
            println!("watchman started (pid {id})");
            0
        }
        Ok(Some(other)) => {
            println!("watchman already watching (pid {other})");
            0
        }
        Err(code) => code,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The key and values of the reason an answer of `ns start-watchman` comes down to.
    fn told(answer: &str) -> serde_json::Value {
        not_armed(why_not_armed(answer)).words.json()
    }

    #[test]
    fn a_reason_is_read_back_with_the_values_it_was_printed_with() {
        let printed = |why: &str| format!("{SAYS}{why}\n");
        let blocked = NOT_WRITTEN.says(&[&"/work/watchman.log", &"Is a directory"]);
        assert_eq!(
            told(&printed(&blocked)),
            json!({ "key": "watchNotWritten", "values": {
                "path": "/work/watchman.log", "error": "Is a directory"
            } })
        );
        assert_eq!(
            told(&printed(&LATE.says(&[]))),
            json!({ "key": "watchLate", "values": {} })
        );
        let with_last_line = format!("{}the lock is held\n", printed(&EXITED.says(&[&3])));
        assert_eq!(
            told(&with_last_line),
            json!({ "key": "watchLastLine", "values": {
                "why": { "key": "watchExited", "values": { "status": "3" } },
                "said": "the lock is held"
            } })
        );
        assert_eq!(
            told(&printed("--project is required")),
            json!({ "key": "watchQuoted", "values": { "said": "--project is required" } })
        );
    }
}
