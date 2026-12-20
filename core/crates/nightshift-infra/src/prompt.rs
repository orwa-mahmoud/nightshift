//! What a session Nightshift starts is told, and how it gets there. The process list shows every
//! user of the computer each program's arguments, so a host's CLI reads its prompt from its
//! standard input, and a command the owner wrote, which takes it as an argument, is given only the
//! part that says nothing private.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use crate::site::Site;
use crate::{hosts, write};

/// What starts the name of a prompt's file, beside the shift's record of its worker.
const FILE: &str = "worker-prompt";

/// The prompt of one session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prompt {
    pub text: String,
    /// What the session is told of the character it acts as and its skills; empty for neither.
    pub brief: String,
    /// The command that prints the brief.
    pub command: String,
}

impl From<String> for Prompt {
    fn from(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

impl Prompt {
    /// All of it, for its session alone.
    #[must_use]
    pub fn whole(&self) -> String {
        if self.brief.is_empty() {
            self.text.clone()
        } else {
            format!("{}\n\n{}", self.text, self.brief)
        }
    }

    /// What may stand in the process list: the brief is left for the session to read.
    #[must_use]
    pub fn shown(&self) -> String {
        if self.brief.is_empty() {
            self.text.clone()
        } else {
            format!("{}\n\nFirst run `{}`: it prints the character and the skills you work with in this shift. Work as it says.", self.text, self.command)
        }
    }

    /// What to say of a launch of `program`, which takes the prompt as an argument; `None` when
    /// nothing was held back from it.
    #[must_use]
    pub fn held_back(&self, program: &str) -> Option<String> {
        (!self.brief.is_empty()).then(|| format!("{program} takes its prompt on its command line, which every user of the computer can read, so its character is not there: the agent reads it with `{}`", self.command))
    }
}

/// Why `host` cannot be given `text`; `None` when it can, or says no limit.
#[must_use]
pub fn refused(host: &str, text: &str) -> Option<String> {
    if text.contains('\0') {
        return Some("holds a NUL character, which no agent can be given: take it out".to_owned());
    }
    let most: usize = hosts::field(host, "PROMPT_LIMIT")?.parse().ok()?;
    let length = text.chars().count();
    (length > most).then(|| {
        format!("is {length} characters long, and {host} takes at most {most}: shorten it")
    })
}

/// Write `text` where only the user can read it, for a session of `site` to take as its input.
///
/// # Errors
/// The layout keeps no worker record, or the file cannot be written.
pub fn keep(site: &Site, text: &str) -> io::Result<PathBuf> {
    let record = site
        .path("worker-result")
        .ok_or_else(|| io::Error::other("this layout keeps no worker result"))?;
    let file = record.with_file_name(format!("{FILE}.{}", std::process::id()));
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    write::replace_private(&file, text)?;
    Ok(file)
}

/// `text` as a session's standard input, on no disk once the session is started.
///
/// # Errors
/// As [`keep`], or the file cannot be opened or taken away.
pub fn input(site: &Site, text: &str) -> io::Result<File> {
    let file = keep(site, text)?;
    let open = File::open(&file);
    drop_file(&file)?;
    open
}

/// Take a prompt's file away; one that is gone already is as good.
///
/// # Errors
/// It is there and cannot be removed.
pub fn drop_file(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
