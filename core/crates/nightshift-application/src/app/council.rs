//! Planning councils in the Plan Room. Each participant is an ordinary plan conversation on its
//! own host, connection and model; the council asks them, collects their answers, runs the
//! exchange its autonomy allows, and keeps every answer, edit, verification and decision. Editors
//! change the plan through the council's own tools, which write through `ns plan-write` under the
//! site lock; the owner's decisions go on the plan's record through `ns plan-record`. The
//! council's own record is kept in the app's store, beside the conversations.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};

use serde_json::{json, Map, Value};

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::character::{self as characters, Scope, Work, WorkKind};
use nightshift_domain::chat::Purpose;
use nightshift_domain::council::{
    self as domain, Action, Context, Entry, Participant, Replace, Settings, Target, Tools,
};
use nightshift_domain::line_ends::one_line;
use nightshift_domain::punch::shift_name_or;
use nightshift_infra::app_store::{AppStore, Lazy};

use super::catalog::Sink;
use super::chat::{Chat, ChatError, SessionTools};
use super::contract::value;

mod asking;
mod following;
mod members;
mod plan_files;
mod record;
pub use plan_files::{NsPlans, PlanFiles, PlanText, Written};

/// Why a council request did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CouncilError {
    Unknown(String),
    /// The request cannot be done as asked, in words a person reads.
    Invalid(String),
    /// A round is going on; the owner stops it or waits.
    Busy,
    Store(String),
}

fn from_chat(e: ChatError) -> CouncilError {
    match e {
        ChatError::Unknown(id) => CouncilError::Unknown(id),
        ChatError::Invalid(why) => CouncilError::Invalid(why),
        ChatError::Answering => CouncilError::Busy,
        other => CouncilError::Store(format!("{other:?}")),
    }
}

/// The character a participant was given: its id, and its name and the time when it was.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Bound {
    id: String,
    name: String,
    at: String,
}

/// One participant as the council keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Member {
    p: Participant,
    seat: Seat,
    session: String,
    /// The character it alone acts as; `None` follows the project's or the person's choice.
    character: Option<Bound>,
    /// Whether it has been told who it is in the council.
    introduced: bool,
    used: Option<u64>,
    warned: bool,
    /// Its usage reached the owner's budget: it takes no more turns.
    spent: bool,
}

impl Member {
    /// Applies a renaming: each part `change` names replaces the member's own, and the
    /// character it alone acts as, when `character` names the change.
    fn rename(&mut self, change: &Renaming, character: Option<&Option<Bound>>) {
        if let Some(label) = &change.label {
            label.trim().clone_into(&mut self.p.label);
        }
        if let Some(groups) = &change.groups {
            self.p.groups.clone_from(groups);
        }
        if let Some(context) = change.context {
            self.p.context = context;
        }
        if let Some(bound) = character {
            self.character.clone_from(bound);
        }
    }

    /// Weigh what it has used against `settings`, after they changed: one under its budget again
    /// takes turns again, and one past it takes no more. Answers its usage when it just ran out.
    fn weigh(&mut self, settings: &Settings) -> Option<u64> {
        let reached = |warned| {
            self.used
                .and_then(|t| domain::usage_check(t, settings, warned))
        };
        let spent = reached(true) == Some(true);
        let warned = self.warned && reached(false).is_some();
        let ran_out = spent && !self.spent;
        (self.spent, self.warned) = (spent, warned);
        self.used.filter(|_| ran_out)
    }
}

/// Checks that `label` is not empty and that no member but `participant` is called it.
fn label_free(members: &[Member], participant: &str, label: &str) -> Result<(), CouncilError> {
    let taken = members
        .iter()
        .any(|m| m.p.id != participant && m.p.label.eq_ignore_ascii_case(label.trim()));
    if label.trim().is_empty() {
        return Err(CouncilError::Invalid("a participant needs a name".into()));
    }
    if taken {
        return Err(CouncilError::Invalid(format!(
            "another participant is called {label}: choose another name"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Council {
    id: String,
    project_id: String,
    project: PathBuf,
    plan_key: String,
    /// The plan's identity; `None` for one kept before councils recorded it, whose plan is gone.
    plan: Option<String>,
    /// The plan's title when the council started: its name once the plan is gone.
    title: String,
    created_at: String,
    settings: Settings,
    members: Vec<Member>,
    entries: Vec<(Entry, String)>,
    questions: usize,
}

struct Live {
    council: Council,
    busy: bool,
    stopping: bool,
    answering: BTreeSet<String>,
    /// Edits that wait to be read back once the round in hand ends: the editor and the revision.
    to_verify: Vec<(String, String)>,
}

/// Every planning council of the app.
pub struct Councils {
    me: Weak<Councils>,
    chat: Arc<Chat>,
    sink: Arc<dyn Sink>,
    plans: Arc<dyn PlanFiles>,
    store: Lazy,
    live: Mutex<BTreeMap<String, Live>>,
    /// Told whenever a participant's turn ends, so a turn waiting for that participant takes it.
    freed: Condvar,
}

fn now() -> String {
    nightshift_infra::clock::utc_millis()
}

fn tools() -> Tools {
    Tools {
        read: value("COUNCIL_TOOLS", "read").to_owned(),
        edit: value("COUNCIL_TOOLS", "edit").to_owned(),
    }
}

impl Council {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id, "projectId": self.project_id, "project": self.project.display().to_string(),
            "planKey": self.plan_key, "planId": self.plan, "title": self.title, "createdAt": self.created_at,
            "settings": self.settings.to_json(), "questions": self.questions,
            "participants": self.members.iter().map(|m| json!({
                "id": m.p.id, "label": m.p.label, "groups": m.p.groups,
                "context": m.p.context.map(record::context_key), "left": m.p.left, "seen": m.p.seen,
                "seat": m.seat.to_json(), "sessionId": m.session, "introduced": m.introduced,
                "usedTokens": m.used, "warned": m.warned, "spent": m.spent,
                "character": m.character.as_ref().map(|b| json!({ "id": b.id, "name": b.name, "at": b.at })),
            })).collect::<Vec<_>>(),
            "entries": self.entries.iter().map(|(e, at)| record::entry_json(e, at)).collect::<Vec<_>>(),
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let members = v
            .get("participants")?
            .as_array()?
            .iter()
            .map(|m| {
                let t = |k: &str| m.get(k).and_then(Value::as_str).map(str::to_owned);
                // A participant kept before characters were given has none.
                let character = match m.get("character") {
                    None | Some(Value::Null) => None,
                    Some(b) => {
                        let bt = |k: &str| b.get(k).and_then(Value::as_str).map(str::to_owned);
                        Some(Bound {
                            id: bt("id")?,
                            name: bt("name")?,
                            at: bt("at")?,
                        })
                    }
                };
                Some(Member {
                    p: Participant {
                        id: t("id")?,
                        label: t("label")?,
                        groups: m
                            .get("groups")?
                            .as_array()?
                            .iter()
                            .filter_map(|g| g.as_str().map(str::to_owned))
                            .collect(),
                        context: t("context").as_deref().and_then(domain::context_of),
                        left: m.get("left")?.as_bool()?,
                        seen: usize::try_from(m.get("seen")?.as_u64()?).ok()?,
                    },
                    seat: Seat::from_json(m.get("seat")?)?,
                    session: t("sessionId")?,
                    character,
                    introduced: m.get("introduced")?.as_bool()?,
                    used: m.get("usedTokens").and_then(Value::as_u64),
                    warned: m.get("warned")?.as_bool()?,
                    spent: m.get("spent")?.as_bool()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            id: s("id")?,
            project_id: s("projectId")?,
            project: PathBuf::from(s("project")?),
            plan_key: s("planKey")?,
            plan: s("planId"),
            title: s("title")?,
            created_at: s("createdAt")?,
            settings: Settings::default().with(v.get("settings")?).ok()?,
            members,
            entries: v
                .get("entries")?
                .as_array()?
                .iter()
                .map(record::entry_of)
                .collect::<Option<Vec<_>>>()?,
            questions: usize::try_from(v.get("questions")?.as_u64()?).ok()?,
        })
    }

    fn participants(&self) -> Vec<Participant> {
        self.members.iter().map(|m| m.p.clone()).collect()
    }

    fn label(&self, id: &str) -> String {
        self.members
            .iter()
            .find(|m| m.p.id == id)
            .map_or_else(|| id.to_owned(), |m| m.p.label.clone())
    }

    fn entries(&self) -> Vec<Entry> {
        self.entries.iter().map(|(e, _)| e.clone()).collect()
    }
}

/// One participant a council's start or a join names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joining {
    pub seat: Seat,
    pub label: Option<String>,
    pub groups: Vec<String>,
    pub context: Option<Context>,
    /// The character it alone acts as; `None` follows the project's or the person's choice.
    pub character: Option<String>,
}

/// A change to one participant; `context: Some(None)` follows the council again, and
/// `character: Some(None)` follows the project's or the person's choice again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Renaming {
    pub label: Option<String>,
    pub groups: Option<Vec<String>>,
    pub context: Option<Option<Context>>,
    pub character: Option<Option<String>>,
}

/// Who a message goes to and what it asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    pub action: Action,
    /// Participants or groups named; `None` reads the `@names` in the text.
    pub to: Option<Vec<String>>,
    /// Who asks: the owner, or a representative within its delegation.
    pub by: String,
}

/// Who hears the answers a consultation brings.
pub trait Heard: Send + Sync {
    /// `participant`, by id, answered `text`.
    fn answer(&self, participant: &str, text: &str);
    /// Nothing more will come.
    fn ended(&self);
}

/// Participants asked one thing outside the council's own rounds.
pub struct Consult {
    /// The participants asked, by id, in the order they answer.
    pub to: Vec<String>,
    pub text: String,
    pub action: Action,
    /// Who asks: the owner, or a representative within its delegation.
    pub by: String,
    /// No one sees another's answer before giving its own.
    pub independent: bool,
    /// After the first answers, one exchange in which each sees the others', and what its answer is
    /// asked to end with; none for no exchange.
    pub exchange: Option<String>,
    pub pace: domain::Pace,
    pub heard: Arc<dyn Heard>,
}

impl Councils {
    /// The councils kept in `app_folder`, their participants on `chat`, their plans in `plans`.
    #[must_use]
    pub fn new(
        chat: &Arc<Chat>,
        sink: Arc<dyn Sink>,
        app_folder: PathBuf,
        plans: Arc<dyn PlanFiles>,
    ) -> Arc<Self> {
        let councils = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            chat: Arc::clone(chat),
            sink,
            plans,
            store: Lazy::new(app_folder),
            live: Mutex::new(BTreeMap::new()),
            freed: Condvar::new(),
        });
        let offered: Weak<dyn SessionTools> = Arc::downgrade(&councils) as Weak<dyn SessionTools>;
        chat.offer_tools(offered);
        councils
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Live>> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn with_store<T>(
        &self,
        work: impl FnOnce(&AppStore) -> Result<T, String>,
    ) -> Result<T, CouncilError> {
        self.store.with(work).map_err(CouncilError::Store)
    }

    /// Load the councils kept from earlier runs of the app; no round is going on in any. One this
    /// version cannot read, such as a newer one's, is left out and does not keep the app from opening.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn load(&self) -> Result<(), CouncilError> {
        for (id, text) in self.with_store(AppStore::councils)? {
            let read = serde_json::from_str::<Value>(&text);
            let Some(council) = read.ok().as_ref().and_then(Council::from_json) else {
                eprintln!(
                    "ns ui: the planning council {id} is left out, and its record stays as it is: this version cannot read it"
                );
                continue;
            };
            self.lock().insert(
                id,
                Live {
                    council,
                    busy: false,
                    stopping: false,
                    answering: BTreeSet::new(),
                    to_verify: Vec::new(),
                },
            );
        }
        self.follow_plans(|_| true);
        Ok(())
    }

    /// Keep the council as it stands and tell the screens it changed.
    fn keep(&self, id: &str) {
        let Some(council) = self.lock().get(id).map(|l| l.council.clone()) else {
            return;
        };
        let kept = self.with_store(|store| store.put_council(id, &council.to_json().to_string()));
        if let Err(e) = kept {
            eprintln!("ns ui: keeping the planning council {id} failed: {e:?}");
        }
        self.sink.publish(&json!({
            "type": value("EVENT_TYPES", "councilChanged"),
            "councilId": id, "projectId": council.project_id, "at": now(),
        }));
    }

    fn record(&self, id: &str, entry: Entry) {
        if let Some(l) = self.lock().get_mut(id) {
            l.council.entries.push((entry, now()));
        }
        self.keep(id);
    }

    fn with_council<T>(
        &self,
        id: &str,
        work: impl FnOnce(&mut Live) -> Result<T, CouncilError>,
    ) -> Result<T, CouncilError> {
        let mut all = self.lock();
        let live = all
            .get_mut(id)
            .ok_or_else(|| CouncilError::Unknown(id.to_owned()))?;
        work(live)
    }

    /// A participant's plan conversation, started on its seat in the council's project.
    fn member(
        &self,
        project_id: &str,
        plan: &str,
        joining: &Joining,
        taken: &[Member],
    ) -> Result<Member, CouncilError> {
        let character = joining
            .character
            .as_deref()
            .map(|c| self.bound(c))
            .transpose()?;
        let session = self
            .chat
            .start_on(
                &joining.seat,
                Purpose::Plan,
                Some(project_id.to_owned()),
                None,
            )
            .map_err(from_chat)?;
        if let Some(b) = &character {
            // Its conversation acts as the participant's character.
            self.chat
                .choose_character(&session.id, Some(b.id.clone()))
                .map_err(from_chat)?;
        }
        let id = nightshift_infra::ids::random_id();
        let base = joining
            .label
            .clone()
            .filter(|l| !l.trim().is_empty())
            .or_else(|| character.as_ref().map(|b| b.name.clone()))
            .unwrap_or_else(|| {
                let host = crate::host_registry::title(&joining.seat.host);
                joining.seat.model.as_ref().map_or(host.clone(), |m| {
                    format!(
                        "{host} {}",
                        super::agents::model_name(&joining.seat.host, m)
                    )
                })
            });
        // Two participants never answer to the same name.
        let mut label = base.clone();
        let mut n = 2;
        while taken.iter().any(|m| m.p.label.eq_ignore_ascii_case(&label)) {
            label = format!("{base} {n}");
            n += 1;
        }
        self.name_conversation(&session.id, plan, &label)?;
        Ok(Member {
            p: Participant {
                id,
                label,
                groups: joining.groups.clone(),
                context: joining.context,
                left: false,
                seen: 0,
            },
            seat: joining.seat.clone(),
            session: session.id,
            character,
            introduced: false,
            used: None,
            warned: false,
            spent: false,
        })
    }

    /// Call a participant's conversation by the plan it is about and its own name, rather than by
    /// the instructions it opens with.
    fn name_conversation(
        &self,
        session: &str,
        plan: &str,
        label: &str,
    ) -> Result<(), CouncilError> {
        self.chat
            .entitle(session, &format!("{plan} · {label}"))
            .map_err(from_chat)
    }

    /// The character `id`, as a participant is given it now.
    fn bound(&self, id: &str) -> Result<Bound, CouncilError> {
        let book = self.chat.book().map_err(from_chat)?;
        let c = book.usable(id).map_err(CouncilError::Invalid)?;
        Ok(Bound {
            id: c.id.clone(),
            name: c.name.clone(),
            at: now(),
        })
    }

    /// Every participant given the character `id`, as it was when it was given: newest first.
    #[must_use]
    pub fn bound_to(&self, id: &str) -> Vec<Work> {
        let holds = |c: &Council| {
            c.members
                .iter()
                .any(|m| m.character.as_ref().is_some_and(|b| b.id == id))
        };
        let work = self
            .those(holds)
            .iter()
            .flat_map(|(c, _)| {
                let title = self.title(c);
                c.members.iter().filter_map(move |m| {
                    let b = m.character.as_ref().filter(|b| b.id == id)?;
                    Some(Work {
                        kind: WorkKind::Participant,
                        id: m.p.id.clone(),
                        council: Some(c.id.clone()),
                        title: format!("{title} · {}", m.p.label),
                        host: m.seat.host.clone(),
                        model: m.seat.model.clone(),
                        name_then: b.name.clone(),
                        at: b.at.clone(),
                    })
                })
            })
            .collect();
        characters::newest_first(work)
    }

    /// Start a council on one of `project_id`'s waiting plans with `joining`, its settings
    /// `settings` laid over the defaults. Answers its id.
    ///
    /// # Errors
    /// No such project or plan, a participant whose seat cannot hold a conversation, or settings
    /// that are not ones.
    pub fn start(
        &self,
        project_id: &str,
        plan_key: &str,
        joining: &[Joining],
        settings: Option<&Value>,
    ) -> Result<String, CouncilError> {
        let project = super::projects::by_id(project_id)
            .map_err(|e| CouncilError::Store(format!("{e:?}")))?
            .ok_or_else(|| CouncilError::Unknown(project_id.to_owned()))?;
        let project_path = PathBuf::from(&project.path);
        let plan = self
            .plans
            .read(&project_path, plan_key)
            .map_err(|_| CouncilError::Unknown(plan_key.to_owned()))?;
        let identity = self
            .plans
            .identity(&project_path, plan_key)
            .map_err(CouncilError::Store)?;
        let defaults = Settings::default();
        let settings = match settings {
            Some(change) => defaults.with(change).map_err(CouncilError::Invalid)?,
            None => defaults.clone(),
        };
        let title = shift_name_or(&plan.text, plan_key);
        let mut members = Vec::new();
        let seated = joining
            .iter()
            .enumerate()
            .try_for_each(|(at, j)| -> Result<(), CouncilError> {
                let m = self
                    .member(&project.id, &title, j, &members)
                    .map_err(|e| of_seat(e, at + 1))?;
                members.push(m);
                Ok(())
            })
            .and_then(|()| {
                let everyone: Vec<Participant> = members.iter().map(|m| m.p.clone()).collect();
                settings
                    .naming(&everyone, &defaults)
                    .map_err(CouncilError::Invalid)
            });
        let settings = match seated {
            Ok(settings) => settings,
            Err(e) => {
                self.unseat(&members);
                return Err(e);
            }
        };
        let id = nightshift_infra::ids::random_id();
        let council = Council {
            id: id.clone(),
            project_id: project.id,
            project: project_path,
            plan_key: plan_key.to_owned(),
            plan: identity,
            title,
            created_at: now(),
            settings,
            members,
            entries: Vec::new(),
            questions: 0,
        };
        self.lock().insert(
            id.clone(),
            Live {
                council,
                busy: false,
                stopping: false,
                answering: BTreeSet::new(),
                to_verify: Vec::new(),
            },
        );
        self.keep(&id);
        Ok(id)
    }

    /// Take back the conversations of participants whose council did not start.
    fn unseat(&self, members: &[Member]) {
        for m in members {
            if let Err(e) = self.chat.delete(&m.session) {
                eprintln!(
                    "ns ui: the conversation {} of a council that did not start stayed: {e:?}",
                    m.session
                );
            }
        }
    }

    /// Every council of a project, or of every project, newest first.
    #[must_use]
    pub fn list(&self, project_id: Option<&str>) -> Vec<Value> {
        self.follow_plans(|c| c.plan.is_some() && project_id.is_none_or(|p| c.project_id == p));
        let mut all = self.those(|c| project_id.is_none_or(|p| c.project_id == p));
        all.sort_by(|(a, _), (b, _)| b.created_at.cmp(&a.created_at));
        all.iter().map(|(c, busy)| self.summary(c, *busy)).collect()
    }

    /// The councils `wanted` picks as they stand, each with whether a round is going on.
    fn those(&self, wanted: impl Fn(&Council) -> bool) -> Vec<(Council, bool)> {
        self.lock()
            .values()
            .filter(|l| wanted(&l.council))
            .map(|l| (l.council.clone(), l.busy))
            .collect()
    }

    /// What the council is called: what its plan is called now, a shift's title once it started;
    /// the title it had at the council's start when neither is there any more.
    fn title(&self, c: &Council) -> String {
        self.plans
            .title(&c.project, c.plan_name())
            .unwrap_or_else(|why| {
                eprintln!(
                    "ns ui: what the plan of the planning council {} is called could not be read: {why}",
                    c.id
                );
                None
            })
            .unwrap_or_else(|| c.title.clone())
    }

    fn summary(&self, c: &Council, busy: bool) -> Value {
        json!({ "id": c.id, "projectId": c.project_id, "planKey": c.plan_key, "title": self.title(c), "createdAt": c.created_at, "busy": busy })
    }

    /// A council as the screens show it.
    ///
    /// # Errors
    /// No such council.
    pub fn detail(&self, id: &str) -> Result<Value, CouncilError> {
        self.follow_plans(|c| c.id == id);
        let (council, busy, answering) =
            self.with_council(id, |l| Ok((l.council.clone(), l.busy, l.answering.clone())))?;
        let editors: BTreeSet<String> =
            domain::editors(&council.participants(), &council.settings.editing)
                .iter()
                .map(|p| p.id.clone())
                .collect();
        let participants = council
            .members
            .iter()
            .map(|m| {
                let state = if m.p.left {
                    "left"
                } else if m.spent {
                    "stopped"
                } else if answering.contains(&m.p.id) {
                    "answering"
                } else {
                    "idle"
                };
                // Its conversation's choice is the participant's own, when it has one.
                let mut character = self.chat.session(&m.session).map_err(from_chat)?.character;
                if m.character.is_some() && character.from == Some(Scope::Session) {
                    character.from = Some(Scope::Participant);
                }
                Ok(json!({
                    "id": m.p.id, "label": m.p.label, "seat": m.seat.to_json(), "sessionId": m.session,
                    "groups": m.p.groups, "context": m.p.context.map(record::context_key),
                    "state": value("PARTICIPANT_STATES", state), "edits": editors.contains(&m.p.id),
                    "usedTokens": m.used, "character": character.to_json(),
                }))
            })
            .collect::<Result<Vec<Value>, CouncilError>>()?;
        let revision = self
            .plans
            .read(&council.project, council.plan_name())
            .ok()
            .map(|p| p.revision);
        let running: Map<String, Value> = self
            .chat
            .running()
            .into_iter()
            .map(|(h, n)| (h, json!(n)))
            .collect();
        Ok(json!({
            "council": self.summary(&council, busy),
            "settings": council.settings.to_json(),
            "participants": participants,
            "entries": council.entries.iter().map(|(e, at)| record::entry_json(e, at)).collect::<Vec<_>>(),
            "planRevision": revision,
            "capacity": {
                "cpus": std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
                "running": running,
            },
        }))
    }

    /// Change the council's settings: the parts named are set, the rest stay. A participant that
    /// is under its budget again takes turns again.
    ///
    /// # Errors
    /// No such council, a setting that is not one or cannot take its value, or a participant
    /// named that is nobody in it.
    pub fn change(&self, id: &str, change: &Value) -> Result<(), CouncilError> {
        self.with_council(id, |l| {
            let c = &mut l.council;
            let settings = c
                .settings
                .with(change)
                .and_then(|next| next.naming(&c.participants(), &c.settings))
                .map_err(CouncilError::Invalid)?;
            for m in &mut c.members {
                if let Some(tokens) = m.weigh(&settings) {
                    let participant = m.p.id.clone();
                    c.entries.push((
                        Entry::Usage {
                            participant,
                            tokens,
                            budget: true,
                        },
                        now(),
                    ));
                }
            }
            c.settings = settings;
            Ok(())
        })?;
        self.keep(id);
        Ok(())
    }

    /// Say something to the council: to everyone, a group or one participant. The answers come
    /// in the background as the council's settings say; answers the question's number.
    ///
    /// # Errors
    /// No such council, a round going on, a name that is nobody in it, nobody left to answer, or a
    /// change to the plan asked of nobody who edits it.
    pub fn say(&self, id: &str, message: &Message) -> Result<usize, CouncilError> {
        let (question, asked) = self.with_council(id, |l| {
            if l.busy {
                return Err(CouncilError::Busy);
            }
            let everyone = l.council.participants();
            let target = match &message.to {
                Some(names) if !names.is_empty() => Target::Named(names.clone()),
                _ => domain::target_of(&message.text, &everyone),
            };
            let reached = domain::reached(&everyone, &target, &l.council.settings)
                .map_err(CouncilError::Invalid)?;
            let spent = |id: &str| l.council.members.iter().any(|m| m.p.id == id && m.spent);
            // One past its budget takes no turn, so it is not asked.
            let asked: Vec<String> = reached
                .iter()
                .filter(|p| !spent(&p.id))
                .map(|p| p.id.clone())
                .collect();
            if asked.is_empty() {
                return Err(CouncilError::Invalid(
                    if reached.is_empty() {
                        "nobody is in this council: add a participant first"
                    } else {
                        "everyone this goes to has reached the council's budget: raise the budget, or ask somebody else"
                    }
                    .to_owned(),
                ));
            }
            let edits = domain::editors(&everyone, &l.council.settings.editing);
            if message.action == Action::Apply && !edits.iter().any(|p| asked.contains(&p.id)) {
                return Err(CouncilError::Invalid(
                    "nobody this goes to edits the plan: choose who edits it in the council's settings, or send it to whoever does"
                        .to_owned(),
                ));
            }
            l.council.questions += 1;
            l.busy = true;
            l.stopping = false;
            let question = l.council.questions;
            l.council.entries.push((
                Entry::Asked {
                    question,
                    by: message.by.clone(),
                    action: message.action,
                    to: asked.clone(),
                    text: message.text.clone(),
                },
                now(),
            ));
            Ok((question, asked))
        })?;
        self.keep(id);
        let me = self
            .me
            .upgrade()
            .ok_or_else(|| CouncilError::Store("the councils are closing".into()))?;
        let (cid, action, text) = (id.to_owned(), message.action, message.text.clone());
        std::thread::spawn(move || me.round(&cid, question, action, &text, &asked));
        Ok(question)
    }

    /// Stop the round going on: every participant's turn is ended and nothing more is asked. The
    /// record then says who stopped it, `by`.
    ///
    /// # Errors
    /// No such council.
    pub fn stop(&self, id: &str, by: &str) -> Result<(), CouncilError> {
        let (sessions, stopped) = self.with_council(id, |l| {
            let stopped = !l.stopping && (l.busy || !l.answering.is_empty());
            l.stopping = true;
            let sessions: Vec<String> = l
                .council
                .members
                .iter()
                .filter(|m| l.answering.contains(&m.p.id))
                .map(|m| m.session.clone())
                .collect();
            Ok((sessions, stopped))
        })?;
        if stopped {
            self.record(id, Entry::Stopped { by: by.to_owned() });
        }
        for session in sessions {
            self.end_session(&session);
        }
        Ok(())
    }

    /// End the turn a participant takes in its conversation `session`.
    fn end_session(&self, session: &str) {
        if let Err(e) = self.chat.stop_session(session) {
            eprintln!(
                "ns ui: a council participant's turn in {session} could not be stopped: {e:?}"
            );
        }
    }

    /// Whether the conversation `session` is a participant's of some council.
    #[must_use]
    pub fn holds(&self, session: &str) -> bool {
        self.lock()
            .values()
            .any(|l| l.council.members.iter().any(|m| m.session == session))
    }

    /// Delete the council and its participants' conversations. What was decided stays on the
    /// plan's record, and so does every change to the plan.
    ///
    /// # Errors
    /// No such council, a round is going on in it, or it could not be removed.
    pub fn delete(&self, id: &str) -> Result<(), CouncilError> {
        let (project, sessions) = self.with_council(id, |l| {
            if l.busy || !l.answering.is_empty() {
                return Err(CouncilError::Busy);
            }
            let sessions: Vec<String> = l
                .council
                .members
                .iter()
                .map(|m| m.session.clone())
                .collect();
            Ok((l.council.project_id.clone(), sessions))
        })?;
        for session in sessions {
            match self.chat.delete(&session) {
                // One deleted by an earlier attempt is gone already.
                Ok(()) | Err(ChatError::Unknown(_)) => {}
                Err(e) => return Err(from_chat(e)),
            }
        }
        self.with_store(|store| store.remove_council(id))?;
        self.lock().remove(id);
        self.sink.publish(&json!({
            "type": value("EVENT_TYPES", "councilChanged"),
            "councilId": id, "projectId": project, "at": now(),
        }));
        Ok(())
    }

    /// The owner's answer to a question: kept in the council, and recorded on the plan's record
    /// with every participant's latest position.
    ///
    /// # Errors
    /// No such council or question, or the record cannot be written.
    pub fn decide(
        &self,
        id: &str,
        question: usize,
        by: &str,
        text: &str,
    ) -> Result<(), CouncilError> {
        let council = self.with_council(id, |l| Ok(l.council.clone()))?;
        let asked = council
            .entries
            .iter()
            .find_map(|(e, _)| match e {
                Entry::Asked {
                    question: q, text, ..
                } if *q == question => Some(text.clone()),
                _ => None,
            })
            .ok_or_else(|| {
                CouncilError::Invalid(if council.questions == 0 {
                    "this council was asked nothing yet, so there is no question to decide"
                        .to_owned()
                } else {
                    format!(
                        "this council has no question {question}: its questions go from 1 to {}",
                        council.questions
                    )
                })
            })?;
        if let Err(why) = self.plans.read(&council.project, council.plan_name()) {
            eprintln!(
                "ns ui: the plan of the planning council {id} could not be read to decide on it: {why}"
            );
            return Err(CouncilError::Invalid(
                "the plan this council works on no longer waits: it was started, moved or deleted, so there is no record to put the decision on"
                    .to_owned(),
            ));
        }
        let mut positions: Vec<String> = Vec::new();
        for m in &council.members {
            let latest = council.entries.iter().rev().find_map(|(e, _)| match e {
                Entry::Answered {
                    question: q,
                    participant,
                    text,
                    ..
                } if *q == question && *participant == m.p.id => Some(text.clone()),
                _ => None,
            });
            if let Some(t) = latest {
                positions.push(format!("{}: {}", m.p.label, one_line(&t)));
            }
        }
        let note = format!(
            "council {} · question {question}: {} · {} · decided: {}",
            self.title(&council),
            one_line(&asked),
            positions.join(" | "),
            one_line(text)
        );
        self.plans
            .decide(&council.project, council.plan_name(), by, &note)
            .map_err(CouncilError::Store)?;
        self.record(
            id,
            Entry::Decided {
                question,
                by: by.to_owned(),
                text: text.to_owned(),
            },
        );
        Ok(())
    }

    fn stopping(&self, id: &str) -> bool {
        self.lock().get(id).is_none_or(|l| l.stopping)
    }

    fn label_of(&self, id: &str, participant: &str) -> String {
        self.lock()
            .get(id)
            .map_or_else(|| participant.to_owned(), |l| l.council.label(participant))
    }

    /// The council and participant a conversation belongs to.
    fn seat_of(&self, session: &str) -> Option<(String, String, bool)> {
        let all = self.lock();
        all.values().find_map(|l| {
            let c = &l.council;
            let m = c
                .members
                .iter()
                .find(|m| m.session == session && !m.p.left)?;
            let edits = domain::editors(&c.participants(), &c.settings.editing)
                .iter()
                .any(|p| p.id == m.p.id);
            Some((c.id.clone(), m.p.id.clone(), edits))
        })
    }

    /// Edit the plan for `participant`: from the revision it names, under the lock every writer
    /// uses. A revision the plan has moved on from is refused with the plan as it now stands.
    ///
    /// # Errors
    /// What the agent should do: read the plan again, or fix an edit whose text is not found.
    pub fn edit_plan(
        &self,
        id: &str,
        participant: &str,
        revision: &str,
        edits: &[Replace],
    ) -> Result<String, String> {
        let (project, key) = self
            .lock()
            .get(id)
            .map(|l| (l.council.project.clone(), l.council.plan_name().to_owned()))
            .ok_or_else(|| format!("no council {id}"))?;
        let stale = |now: &PlanText| {
            format!(
            "The plan has moved on to revision {}; your edit was made on revision {revision} and was not written. Read it again and make your change on revision {}. The plan now:\n\n{}",
            now.revision, now.revision, now.text
        )
        };
        let base = self.plans.read(&project, &key)?;
        if base.revision != revision {
            self.record(
                id,
                Entry::Edited {
                    participant: participant.to_owned(),
                    from: revision.to_owned(),
                    to: None,
                },
            );
            return Err(stale(&base));
        }
        let next = domain::apply_edits(&base.text, edits)?;
        match self.plans.write(&project, &key, revision, &next)? {
            Written::Saved(to) => {
                self.record(
                    id,
                    Entry::Edited {
                        participant: participant.to_owned(),
                        from: revision.to_owned(),
                        to: Some(to.clone()),
                    },
                );
                let idle = self
                    .with_council(id, |l| {
                        l.to_verify.push((participant.to_owned(), to.clone()));
                        Ok(!l.busy)
                    })
                    .unwrap_or(false);
                // With no round going on, the read-back happens now; otherwise when the round ends.
                if idle {
                    if let Some(me) = self.me.upgrade() {
                        let cid = id.to_owned();
                        std::thread::spawn(move || me.verify_pending(&cid));
                    }
                }
                Ok(to)
            }
            Written::Stale(now) => {
                self.record(
                    id,
                    Entry::Edited {
                        participant: participant.to_owned(),
                        from: revision.to_owned(),
                        to: None,
                    },
                );
                Err(stale(&now))
            }
        }
    }
}

/// Says which participant of a council's start a refusal is about, by its place from 1.
fn of_seat(e: CouncilError, at: usize) -> CouncilError {
    match e {
        CouncilError::Invalid(why) => CouncilError::Invalid(format!("participant {at}: {why}")),
        other => other,
    }
}

impl SessionTools for Councils {
    fn tools(&self, session: &str) -> Vec<Value> {
        if self.seat_of(session).is_none() {
            return Vec::new();
        }
        let t = tools();
        // An agent reads this list once, and the owner can make it an editor later: everyone is
        // offered the edit, and the call answers who may make it now.
        vec![
            json!({
                "name": t.read,
                "description": "Reads the council's plan: its text and the revision it is at. An edit names the revision it was made on.",
                "inputSchema": { "type": "object", "properties": {} },
            }),
            json!({
                "name": t.edit,
                "description": "Edits the council's plan, for a participant who edits it; anyone else is refused. Each edit replaces text that occurs exactly once with new text, in order. Name the revision you read: an edit made on an older revision is refused with the plan as it now stands.",
                "inputSchema": { "type": "object", "properties": {
                    "revision": { "type": "string", "description": "The revision you read with the read tool." },
                    "edits": { "type": "array", "items": { "type": "object", "properties": {
                        "find": { "type": "string", "description": "Text that occurs exactly once in the plan." },
                        "replace": { "type": "string", "description": "What it becomes." },
                    }, "required": ["find", "replace"] } },
                }, "required": ["revision", "edits"] },
            }),
        ]
    }

    fn call(
        &self,
        session: &str,
        name: &str,
        args: &Map<String, Value>,
    ) -> Option<Result<Value, String>> {
        let t = tools();
        if name != t.read && name != t.edit {
            return None;
        }
        let Some((id, participant, edits)) = self.seat_of(session) else {
            return Some(Err("this conversation is in no planning council".to_owned()));
        };
        if name == t.read {
            let (project, key) = self
                .lock()
                .get(&id)
                .map(|l| (l.council.project.clone(), l.council.plan_name().to_owned()))?;
            return Some(
                self.plans
                    .read(&project, &key)
                    .map(|p| json!({ "revision": p.revision, "text": p.text })),
            );
        }
        if !edits {
            return Some(Err(
                "you do not edit this council's plan; propose the change in your answer".to_owned(),
            ));
        }
        let revision = args.get("revision").and_then(Value::as_str).unwrap_or("");
        // One edit that cannot be read leaves all of them unwritten, so none is lost unseen.
        let parsed: Option<Vec<Replace>> =
            args.get("edits")
                .and_then(Value::as_array)
                .and_then(|list| {
                    list.iter()
                        .map(|e| {
                            Some(Replace {
                                find: e.get("find")?.as_str()?.to_owned(),
                                replace: e.get("replace")?.as_str()?.to_owned(),
                            })
                        })
                        .collect()
                });
        let Some(edits) = parsed.filter(|e| !e.is_empty()) else {
            return Some(Err(
                "nothing was written: name the revision and at least one edit, each with find and replace".to_owned(),
            ));
        };
        Some(
            self.edit_plan(&id, &participant, revision, &edits)
                .map(|to| json!({ "revision": to })),
        )
    }
}
