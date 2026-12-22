//! `ns computer-use`: what a shift uses of the computer, and the command the runtime takes a sample
//! with.

use std::path::PathBuf;

use nightshift_domain::bytes::size;
use nightshift_infra::computer::Computer;
use nightshift_infra::computer_use::{self as record, LAST, VERB};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

use crate::app::computer_use::{self, ComputerUse};
use crate::app::records::RecordError;

const NAME: &str = "computer-use";
const USAGE: &str = include_str!("../../usage/computer-use.txt");

struct Asked {
    project: PathBuf,
    shift: Option<String>,
    /// The one switch the command takes was given.
    switched: bool,
}

fn fail(verb: &str, message: &str) -> u8 {
    eprintln!("{verb}: {message}");
    1
}

/// Reads the arguments of `verb`, which takes the switch `switch`.
fn parse(verb: &str, args: &[String], switch: &str) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: super::default_project(),
        shift: None,
        switched: false,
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
            flag if flag == switch => asked.switched = true,
            other => return Err(fail(verb, &format!("unknown argument: {other}"))),
        }
    }
    Ok(asked)
}

/// The use of the shift that was asked for; without a name, of the one a command acts on.
fn read(asked: &Asked) -> Result<ComputerUse, String> {
    let project = nightshift_infra::paths::resolved(&asked.project)
        .map_err(|_| format!("cannot cd to {}", asked.project.display()))?;
    let workspace = workspace_root(&project).unwrap_or(project);
    let name = match &asked.shift {
        Some(name) => name.clone(),
        None => Site::choose(&workspace, None)?
            .selected_shift()
            .unwrap_or_default(),
    };
    computer_use::named(&workspace, &name).map_err(|e| match e {
        RecordError::NotFound if name.is_empty() => "there is no shift".to_owned(),
        RecordError::NotFound => format!("there is no shift named {name}, live or filed"),
        RecordError::Unreadable(why) => why,
    })
}

/// The computer's own size, in the words of a figure read against it.
fn computer_words(computer: Computer) -> String {
    let memory = computer.memory.map_or_else(|| "unknown".to_owned(), size);
    let cores = computer
        .cores
        .map_or_else(|| "unknown".to_owned(), |cores| cores.to_string());
    format!("memory {memory}, cores {cores}")
}

fn lines(used: &ComputerUse) -> Vec<String> {
    let rule = format!("shift.{}", record::SETTING);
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

/// `ns computer-use [--project DIR] [--shift NAME] [--json]`.
pub fn run(args: &[String]) -> u8 {
    let asked = match parse(NAME, args, "--json") {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    match read(&asked) {
        Ok(used) if asked.switched => println!("{}", used.json()),
        Ok(used) => println!("{}", lines(&used).join("\n")),
        Err(why) => return fail(NAME, &why),
    }
    0
}

/// `ns computer-use-sample --project DIR --shift NAME [--last]`: takes one sample of the shift, or
/// closes the record of one that ended.
pub fn run_sample(args: &[String]) -> u8 {
    let asked = match parse(VERB, args, LAST) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let shift = asked.shift.filter(|name| !name.is_empty());
    let done = Site::open(&asked.project, shift)
        .map_err(|e| format!("the layout table cannot be read: {e}"))
        .and_then(|site| {
            if asked.switched {
                record::close(&site)
            } else {
                record::take(&site)
            }
        });
    match done {
        Ok(()) => 0,
        Err(why) => fail(VERB, &why),
    }
}
