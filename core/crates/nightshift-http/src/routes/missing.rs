//! What there is when a call names a project, a shift, a plan, a draft, a character or a skill that
//! is not there. A screen offers only what exists, so this is for the agents that call by name: the
//! answer names the ones that fit.

use std::path::PathBuf;

use nightshift_application::app::contract::{path_match, status, value};
use nightshift_application::app::records::RecordError;
use nightshift_application::app::{find, projects, shifts};
use nightshift_application::planning::drafts;
use nightshift_application::planning::plans;
use nightshift_application::project::site::Site;
use nightshift_domain::skill::SkillRef;
use nightshift_domain::url_text::percent_decoded;
use serde_json::Value;

use crate::{Answer, Shared};

/// `answer` to a call of `path`; one that found nothing says which of the path's names nothing has,
/// and the names there are.
pub(super) fn named(shared: &Shared, path: &str, answer: Answer) -> Answer {
    if answer.status != status("notFound") {
        return answer;
    }
    let Ok(Value::Object(mut said)) = serde_json::from_slice(&answer.body) else {
        return answer;
    };
    if said.contains_key("detail") {
        return answer;
    }
    let Some(why) = in_project(path).or_else(|| of_the_person(shared, path)) else {
        return answer;
    };
    said.insert("detail".to_owned(), Value::String(why));
    Answer::json(answer.status, &Value::Object(said))
}

/// What `path` names at the start, where `template` has its holes, whether or not it goes on.
fn start(template: &str, path: &str) -> Option<Vec<String>> {
    let parts = template.split('/').count();
    let start: Vec<&str> = path.split('/').take(parts).collect();
    path_match(template, &start.join("/"))
}

/// The project, or the plan, the shift or the draft of it, that `path` names and nothing has.
fn in_project(path: &str) -> Option<String> {
    let within = path.strip_prefix(value("API_PATHS", "projects"))?;
    let (project, _) = within.strip_prefix('/')?.split_once('/')?;
    let project = percent_decoded(project)?;
    let folder = match projects::by_id(&project) {
        Ok(Some(p)) if p.state == projects::State::Ready => PathBuf::from(p.path),
        _ => return Some(find::no_project(&project)),
    };
    let site = || Site::open(&folder, None).ok();
    if let Some(holes) = start(value("PLAN_PATHS", "plan"), path) {
        return plans::named(&site()?, &holes[1]).err();
    }
    if let Some(holes) = start(value("DRAFT_PATHS", "draft"), path) {
        return drafts::named(&site()?, &holes[1]).err();
    }
    let shift = &start(value("SHIFT_PATHS", "shift"), path)?[1];
    match shifts::one(&folder, shift) {
        Err(RecordError::NotFound) => {
            Some(shifts::no_shift(&shifts::recorded(&folder).ok()?, shift))
        }
        _ => None,
    }
}

/// The character, the skill or the library that `path` names and the person has none of.
fn of_the_person(shared: &Shared, path: &str) -> Option<String> {
    let character = start(value("CHARACTER_PATHS", "character"), path);
    // The address of the choices reads as a character's of that name.
    if let Some(holes) = character.filter(|_| path != value("CHARACTER_PATHS", "choices")) {
        let book = shared.characters.book().ok()?;
        let missing = book.find(&holes[0]).is_none();
        return missing.then(|| book.no_character(&holes[0], |_| true));
    }
    let listing = shared.skills.listing().ok()?;
    if let Some(holes) = start(value("SKILL_PATHS", "library"), path) {
        let missing = listing.libraries().all(|(id, _, _)| id != holes[0]);
        return missing.then(|| listing.no_library(&holes[0]));
    }
    let holes = start(value("SKILL_PATHS", "skill"), path)?;
    let asked = SkillRef {
        source: holes[0].clone(),
        key: holes[1].clone(),
    };
    listing
        .find(&asked)
        .is_none()
        .then(|| listing.no_skill(&asked))
}
