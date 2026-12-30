//! `ns computer-use`: what a shift or a whole project uses of the computer, and the command the
//! runtime takes a sample with.

use std::path::PathBuf;

use crate::checkout::project_disk;
use crate::crew::helpers;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::receipt::computer_use::{self as record, LAST, PROJECT_DISK, VERB};
use crate::system::memory::Computer;
use nightshift_domain::bytes;

use crate::app::computer_use::{self, ComputerUse, ProjectUse, ShiftUse};
use crate::app::records::RecordError;
use crate::app::shifts;

const NAME: &str = "computer-use";
const USAGE: &str = include_str!("../../usage/computer-use.txt");
const JSON: &str = "--json";
/// Asks for the whole project in place of one shift.
const TOTAL: &str = "--project-total";

struct Asked {
    project: PathBuf,
    shift: Option<String>,
    /// The switches that were given.
    switches: Vec<String>,
}

impl Asked {
    fn has(&self, switch: &str) -> bool {
        self.switches.iter().any(|given| given == switch)
    }

    /// The project's own folder, which holds its records.
    fn workspace(&self) -> Result<PathBuf, String> {
        let project = crate::system::fs::resolved(&self.project)
            .map_err(|_| format!("cannot cd to {}", self.project.display()))?;
        workspace_root(&project).map_err(|e| e.to_string())
    }
}

fn fail(verb: &str, message: &str) -> u8 {
    eprintln!("{verb}: {message}");
    1
}

/// Reads the arguments of `verb`, which takes these switches.
fn parse(verb: &str, args: &[String], switches: &[&str]) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: super::default_project(),
        shift: None,
        switches: Vec::new(),
    };
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            "--project" | "--shift" => {
                let value = rest
                    .next()
                    .cloned()
                    .ok_or_else(|| fail(verb, &format!("{flag} needs a value")))?;
                if flag == "--shift" {
                    asked.shift = Some(value);
                } else {
                    asked.project = value.into();
                }
            }
            flag if switches.contains(&flag) => asked.switches.push(flag.to_owned()),
            other => return Err(fail(verb, &format!("unknown argument: {other}"))),
        }
    }
    Ok(asked)
}

/// The use of the shift that was asked for; without a name, of the one a command acts on.
fn read(asked: &Asked) -> Result<ComputerUse, String> {
    let workspace = asked.workspace()?;
    let name = match &asked.shift {
        Some(name) => name.clone(),
        None => Site::choose(&workspace, None)?
            .selected_shift()
            .unwrap_or_default(),
    };
    computer_use::named(&workspace, &name).map_err(|e| match e {
        RecordError::NotFound if name.is_empty() => "there is no shift".to_owned(),
        RecordError::NotFound => shifts::all(&workspace).map_or_else(
            |e| format!("the shifts cannot be read: {e:?}"),
            |all| shifts::no_shift(&all, &name),
        ),
        RecordError::Unreadable(why) => why,
    })
}

/// The computer's own size, in the words of a figure read against it.
fn computer_words(computer: Computer) -> String {
    let memory = computer
        .memory
        .map_or_else(|| "unknown".to_owned(), bytes::memory);
    let cores = computer
        .cores
        .map_or_else(|| "unknown".to_owned(), |cores| cores.to_string());
    format!("memory {memory}, cores {cores}")
}

/// The setting as its command and its documentation name it.
fn rule() -> String {
    format!("shift.{}", record::SETTING)
}

fn lines(used: &ComputerUse) -> Vec<String> {
    let rule = rule();
    let (Some(first), Some(last)) = (used.samples.first(), used.samples.last()) else {
        return vec![if used.recording {
            "nothing recorded yet: the first figures come within a minute of work".to_owned()
        } else {
            format!("nothing recorded: {rule} turns the recording on")
        }];
    };
    let mut out = Vec::new();
    if !used.recording {
        out.push(format!("recording: off ({rule} turns it on)"));
    }
    out.extend(
        used.now
            .as_ref()
            .map(|now| format!("now: {}", record::words(now))),
    );
    out.extend(used.highest.map(|highest| format!("highest: {highest}")));
    out.extend(
        used.limits
            .words()
            .iter()
            .map(|limit| format!("note: {limit}")),
    );
    out.push(format!("computer: {}", computer_words(used.computer)));
    out.push(format!(
        "samples: {}, from {} to {}",
        used.samples.len(),
        record::moment(first),
        record::moment(last)
    ));
    if used.inside_session() {
        out.push(
            "inside a session: some agents work inside one session; they are counted, but their \
             memory cannot be told from the session's"
                .to_owned(),
        );
    }
    out
}

fn shift_line(shift: &ShiftUse) -> String {
    let now = shift
        .now
        .as_ref()
        .map(|now| format!("now {}", record::words(now)));
    let highest = shift.highest.map(|highest| format!("highest {highest}"));
    let told: Vec<String> = now.into_iter().chain(highest).collect();
    let told = if told.is_empty() {
        "nothing recorded yet".to_owned()
    } else {
        told.join("; ")
    };
    let told: Vec<&str> = std::iter::once(told.as_str())
        .chain(shift.limits.words())
        .collect();
    format!("{} ({}): {}", shift.title, shift.id, told.join("; "))
}

/// The project's figures, then a line for each of its shifts.
fn project_lines(used: &ProjectUse) -> Vec<String> {
    let mut out = Vec::new();
    if !used.recording {
        out.push(format!("recording: off ({} turns it on)", rule()));
    }
    out.push(used.now.map_or_else(
        || "now: no shift at work tells what it uses".to_owned(),
        |now| format!("now: {now}"),
    ));
    out.push(format!("disk: {}", used.disk));
    out.push(format!("computer: {}", computer_words(used.computer)));
    if used.shifts.is_empty() {
        out.push("shifts: none has recorded anything".to_owned());
    }
    out.extend(used.shifts.iter().map(shift_line));
    if used.unrecorded > 0 {
        let since = used
            .since()
            .map_or_default(|at| format!("; the recording began at {}", record::time(at)));
        out.push(format!(
            "shifts with nothing recorded: {}{since}",
            used.unrecorded
        ));
    }
    out
}

/// What the whole project uses: its lines, or the app's own answer.
fn read_project(asked: &Asked) -> Result<String, String> {
    if asked.shift.is_some() {
        return Err(format!("{TOTAL} and --shift do not go together"));
    }
    let used = computer_use::of_project(&asked.workspace()?).map_err(|e| match e {
        RecordError::NotFound => "the project's shifts were not found".to_owned(),
        RecordError::Unreadable(why) => why,
    })?;
    Ok(if asked.has(JSON) {
        used.json().to_string()
    } else {
        project_lines(&used).join("\n")
    })
}

/// `ns computer-use [--project DIR] [--shift NAME | --project-total] [--json]`.
pub fn run(args: &[String]) -> u8 {
    let asked = match parse(NAME, args, &[JSON, TOTAL]) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let told = if asked.has(TOTAL) {
        read_project(&asked)
    } else {
        read(&asked).map(|used| {
            if asked.has(JSON) {
                used.json().to_string()
            } else {
                lines(&used).join("\n")
            }
        })
    };
    match told {
        Ok(told) => println!("{told}"),
        Err(why) => return fail(NAME, &why),
    }
    0
}

/// `ns computer-use-sample --project DIR --shift NAME [--last | --project-disk]`: takes one sample
/// of the shift and looks for the agents at work beside its own, closes the record of one that ended, or measures the disk of the project.
pub fn run_sample(args: &[String]) -> u8 {
    let asked = match parse(VERB, args, &[LAST, PROJECT_DISK]) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let shift = asked.shift.clone().filter(|name| !name.is_empty());
    let done = Site::open(&asked.project, shift)
        .map_err(|e| format!("the layout table cannot be read: {e}"))
        .and_then(|site| {
            if asked.has(PROJECT_DISK) {
                project_disk::measure(&site)
            } else if asked.has(LAST) {
                record::close(&site)
            } else {
                let looked = helpers::look(&site).map_err(|e| {
                    format!("the agents beside the shift's own were not recorded: {e}")
                });
                record::take(&site).and(looked)
            }
        });
    match done {
        Ok(()) => 0,
        Err(why) => fail(VERB, &why),
    }
}
