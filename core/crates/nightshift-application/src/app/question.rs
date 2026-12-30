//! One question to another agent: it reads, answers and is gone. It takes no item, and on a shift it
//! is one of the agents on record.

use std::path::Path;

use nightshift_domain::asked_agent::{last_result, tokens_told};
use nightshift_domain::helpers::Ended;
use nightshift_domain::worker_choice::launch_choice;

use super::agents::{environment_for, one_request, OneRequest};
use crate::crew::helpers::{self, Question};
use crate::host::hosts;
use crate::project::site::Site;
use crate::system::process::{self, Run as _, Stdio};

/// The question, and who answers it. What is empty is left to the host.
#[derive(Debug, Clone, Default)]
pub struct Asked {
    pub host: String,
    pub connection: String,
    pub model: String,
    pub effort: String,
    /// The item it is about; the one the question names when it says none.
    pub item: String,
    pub question: String,
    /// What the host's CLI is given besides, as it takes it.
    pub options: Vec<String>,
}

/// The request as the CLI of its host takes it, with the variables it runs with.
fn request<'a>(asked: &'a Asked, dir: &'a Path) -> Result<process::Command, String> {
    let host = asked.host.as_str();
    if !hosts::names().iter().any(|name| *name == host) {
        return Err(hosts::no_host(host));
    }
    let connection = Some(asked.connection.as_str()).filter(|c| !c.is_empty());
    let env = environment_for(host, connection)?;
    let spelling = hosts::spelling(host);
    let choice = launch_choice(&spelling, &asked.model, &asked.effort, &asked.options)?;
    let flags = [
        choice.flags,
        hosts::reading_options(host),
        hosts::options(host, "ASK_JSON_ARGS"),
        asked.options.clone(),
    ];
    one_request(&OneRequest {
        host,
        flags: &flags.concat(),
        env: &env,
        words: &asked.question,
        dir,
        // Whether a folder is trusted is the person's to say.
        trusts: false,
    })
}

/// Asks, waits for the answer and gives it. On a shift the agent is on record while it works.
///
/// # Errors
/// The question cannot be put as asked, or the agent gave no answer, with what it said.
pub fn ask(site: Option<&Site>, dir: &Path, asked: &Asked) -> Result<String, String> {
    let mut command = request(asked, dir)?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = command
        .spawn()
        .map_err(|e| format!("{} was not started: {e}", asked.host))?;
    let kept = site.map(|site| {
        let question = Question {
            host: &asked.host,
            model: &asked.model,
            item: &asked.item,
            words: &asked.question,
            pid: child.id(),
        };
        (site, helpers::questioned(site, &question))
    });
    let out = child
        .wait_with_output()
        .map_err(|e| format!("the answer of {} was not read: {e}", asked.host))?;
    let printed = String::from_utf8_lossy(&out.stdout);
    let said = String::from_utf8_lossy(&out.stderr);
    let result = last_result(&printed);
    let answer = result
        .as_ref()
        .and_then(|told| told["result"].as_str())
        .unwrap_or(&printed)
        .trim()
        .to_owned();
    let is_error = result.is_some_and(|told| told["is_error"] == true);
    let is_answered = out.status.success() && !is_error && !answer.is_empty();
    if let Some((site, kept)) = kept {
        let ended = if is_answered {
            Ended::Finished
        } else {
            Ended::Failed
        };
        let tokens = tokens_told(&printed).or_else(|| tokens_told(&said));
        // The answer was paid for: a record that fails is told beside it.
        if let Err(e) = kept.and_then(|key| helpers::answered(site, &key, ended, tokens)) {
            eprintln!("ns: the question to {} was not recorded: {e}", asked.host);
        }
    }
    if is_answered {
        return Ok(answer);
    }
    let why = [answer.as_str(), said.trim()]
        .into_iter()
        .filter(|words| !words.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let trust = hosts::trust_asked(&asked.host, &why).map_or_default(|flag| {
        format!("\nTo trust the folder {}, run the same command with -- {flag} at its end, once the person agrees.", dir.display())
    });
    Err(format!(
        "{} gave no answer (exit {}){}{why}{trust}",
        asked.host,
        out.status
            .code()
            .map_or_else(|| "unknown".to_owned(), |code| code.to_string()),
        if why.is_empty() { "" } else { ": " }
    ))
}
