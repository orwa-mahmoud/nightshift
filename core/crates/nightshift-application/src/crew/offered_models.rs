//! The models each host listed when it was last asked, one file a host. Asking a host starts its
//! CLI and may open a session on the person's sign-in, so a command that is given a model reads
//! this list instead, and says so when the host did not list the model.

use std::io::ErrorKind;
use std::path::PathBuf;

use nightshift_domain::agent_identity::{Model, Origin};
use nightshift_domain::worker_choice::launch_choice;
use serde_json::{json, Value};

use crate::host::hosts;
use crate::installed::core_release;
use crate::system::write;

/// The folder of the per-user store that holds the lists.
const FOLDER: &str = "agent-models";

/// One model as its host listed it.
struct Offered {
    id: String,
    /// The full name behind a short id, when the host gave one.
    full_name: Option<String>,
    /// The efforts it takes; empty when the host did not say.
    efforts: Vec<String>,
}

/// How a model and an effort stand by what their host listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// The host lists them, or it was never asked.
    Listed,
    /// The host does not list the model, which may still run: what to say of it.
    Unlisted(String),
    /// The host lists the model without this effort: the ones it takes.
    NoEffort(String),
}

fn file(host: &str) -> Option<PathBuf> {
    core_release::user_data().map(|dir| dir.join(FOLDER).join(format!("{host}.json")))
}

/// The text kept for `host`; `None` before the host was first asked.
fn text(host: &str) -> Result<Option<String>, String> {
    let Some(file) = file(host) else {
        return Ok(None);
    };
    match crate::system::fs::read_to_string(&file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", file.display())),
    }
}

fn offered(one: &Value) -> Option<Offered> {
    let efforts = one.get("efforts")?.as_array()?;
    Some(Offered {
        id: one.get("id")?.as_str()?.to_owned(),
        full_name: one
            .get("fullName")
            .and_then(Value::as_str)
            .map(str::to_owned),
        efforts: efforts
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
    })
}

/// What `host` listed when it was last asked; `None` before that.
fn kept(host: &str) -> Result<Option<Vec<Offered>>, String> {
    let Some(text) = text(host)? else {
        return Ok(None);
    };
    serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|all| all.as_array()?.iter().map(offered).collect())
        .map(Some)
        .ok_or_else(|| {
            format!(
                "the models {host} listed cannot be read; `ns hosts {host}` asks for them again"
            )
        })
}

/// Keep the models among `models` that `host` itself listed. A host that listed none leaves the
/// last list as it was.
///
/// # Errors
/// No per-user folder is set, or the file cannot be written.
pub fn keep<'a>(host: &str, models: impl Iterator<Item = &'a Model>) -> Result<(), String> {
    let mut all: Vec<Value> = Vec::new();
    for model in models.filter(|m| m.origin == Origin::Discovered) {
        let one = json!({"id": model.id, "fullName": model.full_name, "efforts": model.efforts});
        if !all.contains(&one) {
            all.push(one);
        }
    }
    if all.is_empty() {
        return Ok(());
    }
    let next = Value::Array(all).to_string();
    // A list that cannot be read is replaced by the one the host just gave.
    if text(host).is_ok_and(|held| held.as_deref() == Some(next.as_str())) {
        return Ok(());
    }
    let file = file(host).ok_or("no per-user folder is set")?;
    file.parent()
        .map_or(Ok(()), crate::system::fs::create_dir_all)
        .and_then(|()| write::replace(&file, &next))
        .map_err(|e| format!("cannot write {}: {e}", file.display()))
}

/// The models of `listed` that go by `name`: those with that id, else those with that full name.
/// Two connections of a host may list one model with efforts of their own.
fn going_by<'m>(listed: &'m [Offered], name: &str) -> Vec<&'m Offered> {
    let by_id: Vec<&Offered> = listed.iter().filter(|m| m.id == name).collect();
    if !by_id.is_empty() {
        return by_id;
    }
    listed
        .iter()
        .filter(|m| m.full_name.as_deref() == Some(name))
        .collect()
}

/// How `model` at `effort` stands by what `host` listed when it was last asked. An effort that
/// rides in the model's id is compared as part of it, and one with no model by every model whose
/// efforts the host named.
///
/// # Errors
/// The kept list cannot be read.
pub fn standing(host: &str, model: &str, effort: &str) -> Result<Standing, String> {
    if (model.is_empty() && effort.is_empty()) || !hosts::known(host) {
        return Ok(Standing::Listed);
    }
    let Some(listed) = kept(host)? else {
        return Ok(Standing::Listed);
    };
    let spelled = launch_choice(&hosts::spelling(host), model, effort, &[])
        .map_or_else(|_| model.to_owned(), |choice| choice.model);
    let found: Vec<&Offered> = if model.is_empty() {
        listed.iter().filter(|m| !m.efforts.is_empty()).collect()
    } else {
        going_by(&listed, &spelled)
    };
    if found.is_empty() && model.is_empty() {
        return Ok(Standing::Listed);
    }
    if found.is_empty() {
        return Ok(Standing::Unlisted(format!(
            "{host} did not list the model {spelled} when it was last asked. It is kept, and may still run; `ns hosts {host}` asks again and lists what it offers"
        )));
    }
    let says = found.iter().all(|m| !m.efforts.is_empty());
    let takes = |m: &&Offered| m.efforts.iter().any(|e| e == effort);
    if effort.is_empty() || spelled != model || !says || found.iter().any(takes) {
        return Ok(Standing::Listed);
    }
    let runs = if model.is_empty() {
        "its models"
    } else {
        model
    };
    Ok(Standing::NoEffort(format!(
        "{host} runs {runs} at {}, not at {effort}. If that changed, `ns hosts {host}` asks again",
        each_effort(&found).join(", ")
    )))
}

/// The efforts of `models`, each once, in the order the host named them.
fn each_effort<'m>(models: &[&'m Offered]) -> Vec<&'m str> {
    let mut efforts: Vec<&str> = Vec::new();
    for one in models.iter().flat_map(|m| &m.efforts) {
        if !efforts.contains(&one.as_str()) {
            efforts.push(one);
        }
    }
    efforts
}
