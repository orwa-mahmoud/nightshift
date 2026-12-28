//! `ns release-worktrees`: remove the Builders' worktrees a shift needs no more. The hooks start it
//! beside the work; a person runs it to try again at once.

use std::path::{Path, PathBuf};

use crate::checkout::worktree_cleanup::{sweep, Fate, Swept, When, BUSY, VERB};
use crate::project::site::Site;
use crate::project::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/release-worktrees.txt");

struct Opts {
    project: PathBuf,
    shift: Option<String>,
    when: When,
    /// The one worktree the owner chose.
    worktree: Option<PathBuf>,
    /// Only its build output goes, and the worktree stays.
    build: bool,
    /// The approval of what would be lost with it.
    losing: Option<String>,
    /// Why the Coordinator discards it, for the shift log.
    why: Option<String>,
}

impl Opts {
    /// Take the value of the option `flag`; one that is not named here is the project's.
    fn set(&mut self, flag: &str, value: String) {
        match flag {
            "--shift" => self.shift = Some(value),
            "--worktree" => self.worktree = Some(value.into()),
            "--losing" => self.losing = Some(value),
            "--why" => self.why = Some(value).filter(|why| !why.trim().is_empty()),
            _ => self.project = value.into(),
        }
    }

    /// The options, once they go together.
    fn checked(self) -> Result<Self, u8> {
        if self.when == When::Asked && self.worktree.is_some() {
            return Err(usage_error(
                "--check looks at every worktree of a shift and does not go with --worktree",
            ));
        }
        if self.build && self.worktree.is_none() {
            return Err(usage_error("--build needs --worktree PATH"));
        }
        if self.losing.is_some() && (self.worktree.is_none() || self.build) {
            return Err(usage_error(
                "--losing needs --worktree PATH, without --build",
            ));
        }
        if self.why.is_some() && self.losing.is_none() {
            return Err(usage_error("--why goes with --losing APPROVAL"));
        }
        Ok(self)
    }
}

fn usage_error(message: &str) -> u8 {
    eprintln!("{VERB}: {message}");
    2
}

fn parse(args: &[String]) -> Result<Opts, u8> {
    let mut o = Opts {
        project: super::host_project(),
        shift: None,
        when: When::Working,
        worktree: None,
        build: false,
        losing: None,
        why: None,
    };
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(2);
            }
            "--check" => o.when = When::Asked,
            "--build" => o.build = true,
            "--project" | "--shift" | "--worktree" | "--losing" | "--why" => {
                let value = rest
                    .next()
                    .cloned()
                    .ok_or_else(|| usage_error(&format!("{flag} needs a value")))?;
                o.set(flag, value);
            }
            _ => return Err(usage_error(&format!("unknown argument: {flag}"))),
        }
    }
    o.checked()
}

/// Clear the build output of the worktree at `path`, and say what that did.
fn clear_build(workspace: &Path, path: &Path) -> Result<bool, String> {
    let done = match crate::left_worktrees::clear_build(workspace, path)? {
        Ok(done) => done,
        Err(why) => {
            println!("warn nothing was cleared in {}: {why}", path.display());
            return Ok(false);
        }
    };
    println!(
        "ok cleared the build output in {}, which gave back {}",
        path.display(),
        done.freed
    );
    for kept in &done.kept {
        println!("ok kept {kept}");
    }
    for failed in &done.failed {
        println!("warn not removed: {failed}");
    }
    Ok(done.failed.is_empty())
}

fn release(o: Opts) -> Result<bool, String> {
    let workspace = workspace_root(&o.project).map_err(|e| e.to_string())?;
    if let (Some(path), true) = (&o.worktree, o.build) {
        return clear_build(&workspace, path);
    }
    if let Some(path) = &o.worktree {
        let (gone, line) =
            crate::left_worktrees::remove(&workspace, path, o.losing.as_deref(), o.why.as_deref())?;
        println!("{} {line}", if gone { "ok" } else { "warn" });
        return Ok(gone);
    }
    let site = Site::choose(&workspace, o.shift)?;
    let site = crate::rules::rule_change::of_shift(&site);
    let looked = match sweep(&site, o.when)? {
        Swept::Looked(looked) => looked,
        Swept::Busy => {
            println!("ok {BUSY}");
            return Ok(true);
        }
    };
    let mut good = true;
    for one in &looked {
        match &one.fate {
            Fate::Removed if o.when == When::Asked => println!("ok would have {one}"),
            Fate::Failed(_) => {
                good = false;
                println!("warn {one}");
            }
            _ if one.needs_attention() => println!("warn {one}"),
            _ => println!("ok {one}"),
        }
    }
    if looked.is_empty() {
        println!("ok no Builder's worktree to look at");
    }
    Ok(good)
}

/// `ns release-worktrees [--project DIR] [--shift NAME] [--check]`, or with `[--build | --losing APPROVAL
/// [--why REASON]] --worktree PATH`.
pub fn run(args: &[String]) -> u8 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(code) => return code,
    };
    match release(o) {
        Ok(good) => u8::from(!good),
        Err(why) => {
            eprintln!("{VERB}: {why}");
            1
        }
    }
}
