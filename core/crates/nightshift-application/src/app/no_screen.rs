//! The few actions an agent's call still runs with no screen of the app open: the ones that only
//! change a project's records, through the same verbs a screen's click reaches.

use std::path::Path;

use serde_json::{json, Map, Value};

use nightshift_domain::fits;
use nightshift_infra::labels::{none_named, PRIORITIES};

use super::contract::{list, value};
use super::drafts;
use super::plans::{self, PlansError};
use super::projects;

/// Whether the action `key` runs without a screen.
#[must_use]
pub fn runs(key: &str) -> bool {
    list("NO_SCREEN_ACTIONS").iter().any(|a| a == key)
}

fn refused(id: &str, e: PlansError) -> String {
    match e {
        PlansError::Answered(d) => format!(
            "the decision {id} is already {}; the answer before this one stays",
            d.state.word()
        ),
        PlansError::NotFound => format!("no decision has the id {id}"),
        PlansError::Invalid => format!(
            "the answer to {id} leaves something out: a follow-up names its plan, and an answer in words has a note"
        ),
        PlansError::PluginMissing => "no Nightshift plugin is installed for the app".to_owned(),
        PlansError::Refused(why) => {
            why.unwrap_or_else(|| format!("the records did not take the change to {id}"))
        }
        PlansError::Changed(_) => format!("{id} changed since it was read"),
        PlansError::NotSaved(why) | PlansError::Unreadable(why) => why,
    }
}

/// Refuses an answer nobody can give, and a follow-up into a plan nobody has unless the call asks for
/// a new one, so that a misspelled name never starts a plan.
fn answer_fits(folder: &Path, id: &str, args: &Map<String, Value>) -> Result<(), String> {
    let given = |name: &str| args.get(name).and_then(Value::as_str).unwrap_or("").trim();
    let answer = given("answer");
    if !plans::ANSWERS.contains(&answer) {
        return Err(fits::ANSWER.refusal(answer, plans::ANSWERS));
    }
    let plan = given("plan");
    if answer != plans::FOLLOW_UP || plan.is_empty() || args.get("newPlan") == Some(&json!(true)) {
        return Ok(());
    }
    let site = plans::site(folder).map_err(|e| refused(id, e))?;
    if nightshift_infra::plans::taking(&site, plan).is_some() {
        return Ok(());
    }
    let why = nightshift_infra::plans::no_plan(&site, plan);
    Err(format!(
        "{why}. To start a new one, give its name with newPlan"
    ))
}

/// Runs the action `key` with `args`, and answers what it did.
///
/// # Errors
/// It is not one that runs here, or its records refuse it, in words a person reads.
pub fn run(key: &str, args: &Map<String, Value>) -> Result<Value, String> {
    let given = |name: &str| args.get(name).and_then(Value::as_str);
    let (Some(project), Some(id)) = (given("projectId"), given("decisionId")) else {
        return Err("projectId and decisionId must be text".to_owned());
    };
    let listed = projects::list()?.1;
    let found = listed.iter().find(|p| p.id == project).ok_or_else(|| {
        let named = listed.iter().map(|p| fits::titled(&p.id, &p.name));
        fits::PROJECT.refusal(project, named)
    })?;
    let folder = Path::new(&found.path);
    let answers = key == super::contract::text("ANSWER_ACTION");
    if answers {
        answer_fits(folder, id, args)?;
    }
    let (priorities, _) = drafts::labels(folder)
        .map_err(|e| format!("the labels of {} could not be read: {e:?}", found.name))?;
    let mut labels = Map::new();
    if let Some(said) = given("priority") {
        let key = if said.is_empty() {
            ""
        } else {
            priorities
                .key_of(said)
                .ok_or_else(|| none_named(PRIORITIES, said, priorities.offered()))?
        };
        labels.insert("priority".into(), json!(key));
    }
    if let Some(tags) = args.get("tags") {
        labels.insert("tags".into(), tags.clone());
    }
    let mut decision = None;
    if !labels.is_empty() {
        decision =
            Some(plans::label(folder, id, &Value::Object(labels)).map_err(|e| refused(id, e))?);
    }
    if answers {
        let mut body: Map<String, Value> = ["answer", "note", "plan"]
            .iter()
            .filter_map(|name| Some(((*name).to_owned(), json!(given(name)?))))
            .filter(|(_, v)| v != "")
            .collect();
        // Named, so an answer given before this one stays and this one is refused.
        let name = nightshift_infra::ids::uuid()
            .map_err(|e| format!("the answer could not be named: {e}"))?;
        body.insert("submission".into(), json!(name));
        decision =
            Some(plans::answer(folder, id, &Value::Object(body)).map_err(|e| refused(id, e))?);
    }
    let d = decision.ok_or_else(|| format!("{key} was given nothing to change"))?;
    Ok(
        json!({ "decision": super::look_up::plain(&d.title), "project": found.name, "state": d.state.word(),
        "answer": d.answer, "priority": d.priority, "tags": d.tags }),
    )
}

/// The receipt of a call that ran with no screen to say where it is.
#[must_use]
pub fn receipt(call: &Value, result: Result<Value, String>) -> Value {
    let mut out = json!({
        "key": call["key"], "idempotencyKey": call["idempotencyKey"],
        "state": { "revision": 0, "path": "", "theme": null, "language": null, "dock": null },
    });
    match result {
        Ok(result) => {
            out["status"] = json!(value("RECEIPT_STATUSES", "executed"));
            out["result"] = result;
        }
        Err(why) => {
            out["status"] = json!(value("RECEIPT_STATUSES", "failed"));
            out["reason"] = json!(value("RECEIPT_REASONS", "error"));
            out["detail"] = json!(why);
        }
    }
    out
}
