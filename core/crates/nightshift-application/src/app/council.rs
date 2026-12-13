//! Planning councils in the Plan Room. Each participant is an ordinary plan conversation on its
//! own host, connection and model; the council asks them, collects their answers, runs the
//! exchange its autonomy allows, and keeps every answer, edit, verification and decision. Editors
//! change the plan through the council's own tools, which write through `ns plan-write` under the
//! site lock; the owner's decisions go on the plan's record through `ns plan-record`. The
//! council's own record is kept in the app's store, beside the conversations.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};

use serde_json::{json, Map, Value};

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::character::{self as characters, Scope, Work, WorkKind};
use nightshift_domain::chat::Purpose;
use nightshift_domain::council::{
    self as domain, Action, Context, Entry, Participant, Replace, Settings, Target, Tools,
};
use nightshift_infra::app_store::{AppStore, Lazy};

use super::catalog::Sink;
use super::chat::{Chat, ChatError, SessionTools};
use super::contract::value;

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
        other => CouncilError::Store(format!("{other:?}")),
    }
}

/// A plan's text and the revision it is at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanText {
    pub text: String,
    pub revision: String,
}

/// How a write went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Written {
    /// Written, at this revision.
    Saved(String),
    /// The plan had moved on from the revision the write was made on; this is it now.
    Stale(PlanText),
}

/// Where a council reads and writes its plan, and records the owner's decisions.
pub trait PlanFiles: Send + Sync {
    /// # Errors
    /// No such plan, or it cannot be read.
    fn read(&self, project: &Path, key: &str) -> Result<PlanText, String>;
    /// Replace the plan's text, only while it is still at `base`.
    ///
    /// # Errors
    /// The write cannot be made for any reason but a newer revision.
    fn write(&self, project: &Path, key: &str, base: &str, text: &str) -> Result<Written, String>;
    /// Record the decision `by` made on the plan's record.
    ///
    /// # Errors
    /// The record cannot be written.
    fn decide(&self, project: &Path, key: &str, by: &str, note: &str) -> Result<(), String>;
}

/// The plan files as `ns` keeps them: read from the plans folder, written through `plan-write`,
/// and decisions recorded through `plan-record`.
pub struct NsPlans;

impl PlanFiles for NsPlans {
    fn read(&self, project: &Path, key: &str) -> Result<PlanText, String> {
        let rel = super::plans::plan_path(project, key).map_err(|e| format!("{e:?}"))?;
        let text = std::fs::read_to_string(project.join(&rel))
            .map_err(|e| format!("reading the plan {rel} failed: {e}"))?;
        Ok(PlanText {
            revision: nightshift_infra::plan_record::revision(&text),
            text,
        })
    }

    fn write(&self, project: &Path, key: &str, base: &str, text: &str) -> Result<Written, String> {
        let from = std::env::temp_dir().join(format!(
            "ns-council-{}-{}.md",
            std::process::id(),
            nightshift_infra::ids::random_id()
        ));
        std::fs::write(&from, text)
            .map_err(|e| format!("writing {} failed: {e}", from.display()))?;
        let args = [
            "plan-write".to_owned(),
            "--project".to_owned(),
            project.display().to_string(),
            "--plan".to_owned(),
            key.to_owned(),
            "--revision".to_owned(),
            base.to_owned(),
            "--from".to_owned(),
            from.display().to_string(),
        ];
        let ran = super::verbs::run_accepted(project, &args, &[], |c| c == 0 || c == 1);
        if let Err(e) = std::fs::remove_file(&from) {
            eprintln!("ns ui: the council's draft {} stayed: {e}", from.display());
        }
        let out = ran.map_err(|e| format!("{e:?}"))?;
        if let Some(rev) = out
            .lines()
            .find_map(|l| l.strip_prefix("ok written revision "))
        {
            return Ok(Written::Saved(rev.trim().to_owned()));
        }
        if out.lines().any(|l| l.starts_with("current ")) {
            return self.read(project, key).map(Written::Stale);
        }
        Err(format!("ns plan-write refused: {}", out.trim()))
    }

    fn decide(&self, project: &Path, key: &str, by: &str, note: &str) -> Result<(), String> {
        // The person at the app is the project's Git user when it has one.
        let named = nightshift_infra::site::Site::open(project, None).map_or_else(
            |_| String::new(),
            |site| nightshift_infra::git::user_name(&site),
        );
        let by = if named.trim().is_empty() {
            by.to_owned()
        } else {
            named
        };
        let args = [
            "plan-record".to_owned(),
            "--project".to_owned(),
            project.display().to_string(),
            "--plan".to_owned(),
            key.to_owned(),
            "--action".to_owned(),
            "decided".to_owned(),
            "--by".to_owned(),
            by,
            "--note".to_owned(),
            note.to_owned(),
        ];
        super::verbs::run_accepted(project, &args, &[], |c| c == 0)
            .map(drop)
            .map_err(|e| format!("{e:?}"))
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
}

/// Checks that `label` is not empty and that no member but `participant` is called it.
fn label_free(members: &[Member], participant: &str, label: &str) -> Result<(), CouncilError> {
    let taken = members
        .iter()
        .any(|m| m.p.id != participant && m.p.label.eq_ignore_ascii_case(label));
    if label.trim().is_empty() || taken {
        return Err(CouncilError::Invalid(format!(
            "another participant is called {label}, or the name is empty"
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

fn context_key(c: Context) -> &'static str {
    match c {
        Context::Changes => "changes",
        Context::Transcript => "transcript",
    }
}

fn entry_json(e: &Entry, at: &str) -> Value {
    let mut v = match e {
        Entry::Asked {
            question,
            by,
            action,
            to,
            text,
        } => {
            json!({ "kind": "asked", "question": question, "by": by, "action": action.key(), "to": to, "text": text })
        }
        Entry::Answered {
            question,
            participant,
            independent,
            changed,
            text,
        } => json!({
            "kind": "answered", "question": question, "participant": participant,
            "independent": independent, "changed": changed, "text": text,
        }),
        Entry::Edited {
            participant,
            from,
            to,
        } => {
            json!({ "kind": "edited", "participant": participant, "from": from, "to": to })
        }
        Entry::Verified {
            participant,
            revision,
            text,
        } => {
            json!({ "kind": "verified", "participant": participant, "revision": revision, "text": text })
        }
        Entry::Decided { question, by, text } => {
            json!({ "kind": "decided", "question": question, "by": by, "text": text })
        }
        Entry::Joined { participant } => json!({ "kind": "joined", "participant": participant }),
        Entry::Left { participant } => json!({ "kind": "left", "participant": participant }),
        Entry::Usage {
            participant,
            tokens,
            budget,
        } => {
            json!({ "kind": "usage", "participant": participant, "tokens": tokens, "budget": budget })
        }
    };
    v["at"] = json!(at);
    v
}

fn entry_of(v: &Value) -> Option<(Entry, String)> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let n = |k: &str| {
        v.get(k)
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
    };
    let entry = match s("kind")?.as_str() {
        "asked" => Entry::Asked {
            question: n("question")?,
            by: s("by")?,
            action: Action::of(&s("action")?)?,
            to: v
                .get("to")?
                .as_array()?
                .iter()
                .filter_map(|t| t.as_str().map(str::to_owned))
                .collect(),
            text: s("text")?,
        },
        "answered" => Entry::Answered {
            question: n("question")?,
            participant: s("participant")?,
            independent: v.get("independent")?.as_bool()?,
            changed: v.get("changed").and_then(Value::as_bool),
            text: s("text")?,
        },
        "edited" => Entry::Edited {
            participant: s("participant")?,
            from: s("from")?,
            to: s("to"),
        },
        "verified" => Entry::Verified {
            participant: s("participant")?,
            revision: s("revision")?,
            text: s("text")?,
        },
        "decided" => Entry::Decided {
            question: n("question")?,
            by: s("by")?,
            text: s("text")?,
        },
        "joined" => Entry::Joined {
            participant: s("participant")?,
        },
        "left" => Entry::Left {
            participant: s("participant")?,
        },
        "usage" => Entry::Usage {
            participant: s("participant")?,
            tokens: v.get("tokens")?.as_u64()?,
            budget: v.get("budget")?.as_bool()?,
        },
        _ => return None,
    };
    Some((entry, s("at")?))
}

impl Council {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id, "projectId": self.project_id, "project": self.project.display().to_string(),
            "planKey": self.plan_key, "title": self.title, "createdAt": self.created_at,
            "settings": self.settings.to_json(), "questions": self.questions,
            "participants": self.members.iter().map(|m| json!({
                "id": m.p.id, "label": m.p.label, "groups": m.p.groups,
                "context": m.p.context.map(context_key), "left": m.p.left, "seen": m.p.seen,
                "seat": m.seat.to_json(), "sessionId": m.session, "introduced": m.introduced,
                "usedTokens": m.used, "warned": m.warned, "spent": m.spent,
                "character": m.character.as_ref().map(|b| json!({ "id": b.id, "name": b.name, "at": b.at })),
            })).collect::<Vec<_>>(),
            "entries": self.entries.iter().map(|(e, at)| entry_json(e, at)).collect::<Vec<_>>(),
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
            title: s("title")?,
            created_at: s("createdAt")?,
            settings: Settings::default().with(v.get("settings")?).ok()?,
            members,
            entries: v
                .get("entries")?
                .as_array()?
                .iter()
                .map(entry_of)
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
    /// After the first answers, one exchange in which each sees the others'.
    pub exchange: bool,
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

    /// Load the councils kept from earlier runs of the app; no round is going on in any.
    ///
    /// # Errors
    /// A council's record cannot be read.
    pub fn load(&self) -> Result<(), CouncilError> {
        for (id, text) in self.with_store(AppStore::councils)? {
            let council = serde_json::from_str::<Value>(&text)
                .ok()
                .as_ref()
                .and_then(Council::from_json)
                .ok_or_else(|| {
                    CouncilError::Store(format!("the planning council {id} cannot be read"))
                })?;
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
                joining
                    .seat
                    .model
                    .as_ref()
                    .map_or(host.clone(), |m| format!("{host} {m}"))
            });
        // Two participants never answer to the same name.
        let mut label = base.clone();
        let mut n = 2;
        while taken.iter().any(|m| m.p.label.eq_ignore_ascii_case(&label)) {
            label = format!("{base} {n}");
            n += 1;
        }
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
        let all = self.lock();
        let work = all
            .values()
            .flat_map(|l| {
                let c = &l.council;
                c.members.iter().filter_map(move |m| {
                    let b = m.character.as_ref().filter(|b| b.id == id)?;
                    Some(Work {
                        kind: WorkKind::Participant,
                        id: m.p.id.clone(),
                        council: Some(c.id.clone()),
                        title: format!("{} · {}", c.title, m.p.label),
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
        self.plans
            .read(&project_path, plan_key)
            .map_err(|_| CouncilError::Unknown(plan_key.to_owned()))?;
        let settings = match settings {
            Some(change) => Settings::default()
                .with(change)
                .map_err(|f| CouncilError::Invalid(format!("the setting {f} is not one")))?,
            None => Settings::default(),
        };
        let mut members = Vec::new();
        for j in joining {
            let m = self.member(project_id, j, &members)?;
            members.push(m);
        }
        let id = nightshift_infra::ids::random_id();
        let council = Council {
            id: id.clone(),
            project_id: project_id.to_owned(),
            project: project_path,
            plan_key: plan_key.to_owned(),
            title: format!("{} · {plan_key}", project.name),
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

    /// Every council of a project, or of every project, newest first.
    #[must_use]
    pub fn list(&self, project_id: Option<&str>) -> Vec<Value> {
        let all = self.lock();
        let mut out: Vec<(&String, Value)> = all
            .values()
            .filter(|l| project_id.is_none_or(|p| l.council.project_id == p))
            .map(|l| (&l.council.created_at, Self::summary(l)))
            .collect();
        out.sort_by(|a, b| b.0.cmp(a.0));
        out.into_iter().map(|(_, v)| v).collect()
    }

    fn summary(l: &Live) -> Value {
        let c = &l.council;
        json!({ "id": c.id, "projectId": c.project_id, "planKey": c.plan_key, "title": c.title, "createdAt": c.created_at, "busy": l.busy })
    }

    /// A council as the screens show it.
    ///
    /// # Errors
    /// No such council.
    pub fn detail(&self, id: &str) -> Result<Value, CouncilError> {
        let (summary, council, answering) = self.with_council(id, |l| {
            Ok((Self::summary(l), l.council.clone(), l.answering.clone()))
        })?;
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
                    "groups": m.p.groups, "context": m.p.context.map(context_key),
                    "state": value("PARTICIPANT_STATES", state), "edits": editors.contains(&m.p.id),
                    "usedTokens": m.used, "character": character.to_json(),
                }))
            })
            .collect::<Result<Vec<Value>, CouncilError>>()?;
        let revision = self
            .plans
            .read(&council.project, &council.plan_key)
            .ok()
            .map(|p| p.revision);
        let running: Map<String, Value> = self
            .chat
            .running()
            .into_iter()
            .map(|(h, n)| (h, json!(n)))
            .collect();
        Ok(json!({
            "council": summary,
            "settings": council.settings.to_json(),
            "participants": participants,
            "entries": council.entries.iter().map(|(e, at)| entry_json(e, at)).collect::<Vec<_>>(),
            "planRevision": revision,
            "capacity": {
                "cpus": std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
                "running": running,
            },
        }))
    }

    /// Change the council's settings: the parts named are set, the rest stay.
    ///
    /// # Errors
    /// No such council, or a setting that is not one, named.
    pub fn change(&self, id: &str, change: &Value) -> Result<(), CouncilError> {
        self.with_council(id, |l| {
            l.council.settings = l
                .council
                .settings
                .with(change)
                .map_err(|f| CouncilError::Invalid(format!("the setting {f} is not one")))?;
            Ok(())
        })?;
        self.keep(id);
        Ok(())
    }

    /// A participant joins at any point; its first message tells it what its context setting names.
    ///
    /// # Errors
    /// No such council, or a seat that cannot hold a conversation.
    pub fn join(&self, id: &str, joining: &Joining) -> Result<String, CouncilError> {
        let (project_id, taken) = self.with_council(id, |l| {
            Ok((l.council.project_id.clone(), l.council.members.clone()))
        })?;
        let m = self.member(&project_id, joining, &taken)?;
        let pid = m.p.id.clone();
        self.with_council(id, |l| {
            l.council.members.push(m);
            Ok(())
        })?;
        self.record(
            id,
            Entry::Joined {
                participant: pid.clone(),
            },
        );
        Ok(pid)
    }

    /// A participant leaves; what it said stays in the council's record.
    ///
    /// # Errors
    /// No such council or participant.
    pub fn leave(&self, id: &str, participant: &str) -> Result<(), CouncilError> {
        let session = self.with_council(id, |l| {
            let m = l
                .council
                .members
                .iter_mut()
                .find(|m| m.p.id == participant && !m.p.left)
                .ok_or_else(|| CouncilError::Unknown(participant.to_owned()))?;
            m.p.left = true;
            Ok(m.session.clone())
        })?;
        self.record(
            id,
            Entry::Left {
                participant: participant.to_owned(),
            },
        );
        match self.chat.stop_session(&session) {
            Ok(()) | Err(ChatError::Unknown(_)) => Ok(()),
            Err(e) => Err(from_chat(e)),
        }
    }

    /// Rename a participant, put it in groups, or set what it alone is told.
    ///
    /// # Errors
    /// No such council or participant, or a label another participant has.
    pub fn rename(
        &self,
        id: &str,
        participant: &str,
        change: &Renaming,
    ) -> Result<(), CouncilError> {
        let character = match &change.character {
            None => None,
            Some(None) => Some(None),
            Some(Some(c)) => Some(Some(self.bound(c)?)),
        };
        let session = self.with_council(id, |l| {
            if let Some(label) = &change.label {
                label_free(&l.council.members, participant, label)?;
            }
            let m = l
                .council
                .members
                .iter_mut()
                .find(|m| m.p.id == participant)
                .ok_or_else(|| CouncilError::Unknown(participant.to_owned()))?;
            m.rename(change, character.as_ref());
            Ok(m.session.clone())
        })?;
        if let Some(bound) = character {
            self.chat
                .choose_character(&session, bound.map(|b| b.id))
                .map_err(from_chat)?;
        }
        self.keep(id);
        Ok(())
    }

    /// Say something to the council: to everyone, a group or one participant. The answers come
    /// in the background as the council's settings say; answers the question's number.
    ///
    /// # Errors
    /// No such council, a round going on, or a name that is nobody in it.
    pub fn say(&self, id: &str, message: &Message) -> Result<usize, CouncilError> {
        let (question, asked) = self.with_council(id, |l| {
            if l.busy {
                return Err(CouncilError::Busy);
            }
            let target = match &message.to {
                Some(names) if !names.is_empty() => Target::Named(names.clone()),
                _ => domain::target_of(&message.text),
            };
            let everyone = l.council.participants();
            let asked: Vec<String> = domain::reached(&everyone, &target, &l.council.settings)
                .map_err(|n| {
                    CouncilError::Invalid(format!("no participant or group is called {n}"))
                })?
                .iter()
                .map(|p| p.id.clone())
                .collect();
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

    /// Stop the round going on: every participant's turn is ended and nothing more is asked.
    ///
    /// # Errors
    /// No such council.
    pub fn stop(&self, id: &str) -> Result<(), CouncilError> {
        let sessions: Vec<String> = self.with_council(id, |l| {
            l.stopping = true;
            Ok(l.council
                .members
                .iter()
                .filter(|m| l.answering.contains(&m.p.id))
                .map(|m| m.session.clone())
                .collect())
        })?;
        for s in sessions {
            if let Err(e) = self.chat.stop_session(&s) {
                eprintln!("ns ui: a council participant's turn in {s} could not be stopped: {e:?}");
            }
        }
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
            .ok_or_else(|| CouncilError::Unknown(format!("question {question}")))?;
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
            council.title,
            one_line(&asked),
            positions.join(" | "),
            one_line(text)
        );
        self.plans
            .decide(&council.project, &council.plan_key, by, &note)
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

    /// The message one participant is sent: who it is, when it has not been told, what happened
    /// since its last turn as its context setting says, and what it is asked.
    fn prompt(
        &self,
        id: &str,
        participant: &str,
        hide: Option<usize>,
        asked: &str,
    ) -> Option<(String, String)> {
        let mut all = self.lock();
        let l = all.get_mut(id)?;
        let c = &mut l.council;
        let everyone = c.participants();
        let settings = c.settings.clone();
        let entries = c.entries();
        let edits = domain::editors(&everyone, &settings.editing)
            .iter()
            .any(|p| p.id == participant);
        let labels: BTreeMap<String, String> = c
            .members
            .iter()
            .map(|m| (m.p.id.clone(), m.p.label.clone()))
            .collect();
        let label = |pid: &str| labels.get(pid).cloned().unwrap_or_else(|| pid.to_owned());
        let m = c
            .members
            .iter_mut()
            .find(|m| m.p.id == participant && !m.p.left && !m.spent)?;
        let mut out = String::new();
        if !m.introduced {
            let others: Vec<&Participant> = everyone
                .iter()
                .filter(|p| p.id != participant && !p.left)
                .collect();
            out.push_str(&domain::role(&m.p, &others, edits, &settings, &tools()));
            out.push_str("\n\n");
            m.introduced = true;
        }
        let mode = m.p.context.unwrap_or(settings.context);
        let since = domain::context_for(&entries, m.p.seen, mode, hide, &label);
        if !since.trim().is_empty() {
            out.push_str("What happened in the council since your last turn:\n");
            out.push_str(&since);
            out.push('\n');
        }
        out.push_str(asked);
        m.p.seen = entries.len();
        Some((m.session.clone(), out))
    }

    /// One participant's turn: its message sent, its reply read, its usage weighed. `None` when
    /// it takes no turn (it left, its budget is spent, the round was stopped) or gave no reply.
    fn turn(
        &self,
        id: &str,
        participant: &str,
        hide: Option<usize>,
        asked: &str,
    ) -> Option<String> {
        if !self.take_turn(id, participant) {
            return None;
        }
        let Some((session, text)) = self.prompt(id, participant, hide, asked) else {
            self.end_turn(id, participant);
            return None;
        };
        self.keep(id);
        let heard = self.chat.watch(&session);
        let reply = match self.chat.send(&session, &text) {
            Ok(()) => match heard.recv() {
                Ok("done") => self.chat.last_reply(&session).ok(),
                Ok(outcome) => {
                    eprintln!("ns ui: council {id}: {participant}'s turn ended {outcome}");
                    None
                }
                Err(e) => {
                    eprintln!("ns ui: council {id}: {participant}'s turn was not heard: {e}");
                    None
                }
            },
            Err(e) => {
                eprintln!("ns ui: council {id}: {participant} could not be asked: {e:?}");
                None
            }
        };
        let used = self.chat.used_tokens(&session);
        let crossed = self
            .with_council(id, |l| {
                l.answering.remove(participant);
                self.freed.notify_all();
                let settings = l.council.settings.clone();
                let m = l
                    .council
                    .members
                    .iter_mut()
                    .find(|m| m.p.id == participant)
                    .ok_or_else(|| CouncilError::Unknown(participant.to_owned()))?;
                m.used = used.or(m.used);
                let check = m.used.and_then(|t| {
                    domain::usage_check(t, &settings, m.warned).map(|budget| (t, budget))
                });
                if let Some((_, budget)) = check {
                    if budget {
                        m.spent = true;
                    } else {
                        m.warned = true;
                    }
                }
                Ok(check)
            })
            .ok()
            .flatten();
        if let Some((tokens, budget)) = crossed {
            self.record(
                id,
                Entry::Usage {
                    participant: participant.to_owned(),
                    tokens,
                    budget,
                },
            );
        } else {
            self.keep(id);
        }
        reply.filter(|r| !r.trim().is_empty())
    }

    /// Wait until `participant` takes no other turn, then mark it answering: one participant
    /// answers one message at a time, whichever round or proposal asks it. `false` when the
    /// council is gone or its round was stopped.
    fn take_turn(&self, id: &str, participant: &str) -> bool {
        let mut all = self.lock();
        loop {
            match all.get_mut(id) {
                None => return false,
                Some(l) if l.stopping => return false,
                Some(l) if !l.answering.contains(participant) => {
                    l.answering.insert(participant.to_owned());
                    return true;
                }
                Some(_) => {
                    all = self
                        .freed
                        .wait(all)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
            }
        }
    }

    fn end_turn(&self, id: &str, participant: &str) {
        if let Some(l) = self.lock().get_mut(id) {
            l.answering.remove(participant);
        }
        self.freed.notify_all();
    }

    /// Ask each participant in `batch` at once, and keep each answer as it arrives.
    fn ask_batch(
        &self,
        id: &str,
        question: usize,
        batch: &[String],
        hide: Option<usize>,
        asked: &dyn Fn(&str) -> String,
        independent: bool,
    ) -> Vec<(String, String)> {
        let Some(me) = self.me.upgrade() else {
            return Vec::new();
        };
        let handles: Vec<_> = batch
            .iter()
            .map(|p| {
                let (me, cid, pid, text) = (Arc::clone(&me), id.to_owned(), p.clone(), asked(p));
                std::thread::spawn(move || {
                    let answer = me.turn(&cid, &pid, hide, &text)?;
                    me.record(
                        &cid,
                        Entry::Answered {
                            question,
                            participant: pid.clone(),
                            independent,
                            changed: if independent {
                                None
                            } else {
                                domain::position(&answer)
                            },
                            text: answer.clone(),
                        },
                    );
                    Some((pid, answer))
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| {
                h.join().unwrap_or_else(|_| {
                    eprintln!("ns ui: council {id}: a participant's turn panicked");
                    None
                })
            })
            .collect()
    }

    /// One round: the first answers, alone when the settings say so and in the batches the pace
    /// makes, then the exchange the autonomy allows, then the read-backs of any edit.
    fn round(&self, id: &str, question: usize, action: Action, text: &str, asked: &[String]) {
        let Some(council) = self.lock().get(id).map(|l| l.council.clone()) else {
            return;
        };
        let settings = council.settings.clone();
        let everyone = council.participants();
        let picked: Vec<&Participant> = asked
            .iter()
            .filter_map(|a| everyone.iter().find(|p| p.id == *a))
            .collect();
        let independent = settings.independent_first;
        let hide = independent.then_some(question);
        let first = domain::ask(action, text, independent);
        for batch in domain::batches(&picked, settings.pace) {
            let ids: Vec<String> = batch.iter().map(|p| p.id.clone()).collect();
            self.ask_batch(id, question, &ids, hide, &|_| first.clone(), true);
        }
        let exchanges =
            picked.len() > 1 && matches!(action, Action::Ask | Action::Challenge | Action::Compare);
        loop {
            if !exchanges || settings.autonomy == domain::Autonomy::Manual || self.stopping(id) {
                break;
            }
            let changed = self
                .exchange(id, question, &picked, settings.pace, &|_, _| {})
                .iter()
                .any(|(_, answer)| domain::position(answer) == Some(true));
            if settings.autonomy != domain::Autonomy::Autonomous || !changed {
                break;
            }
        }
        self.verify_pending(id);
        if let Some(l) = self.lock().get_mut(id) {
            l.busy = false;
            l.stopping = false;
        }
        self.keep(id);
    }

    /// One exchange: each of `picked` is shown the others' latest answers to `question` and asked
    /// to keep or change its position, in the batches `pace` makes. Each answer is handed to
    /// `heard` as its batch ends; answers every answer given.
    fn exchange(
        &self,
        id: &str,
        question: usize,
        picked: &[&Participant],
        pace: domain::Pace,
        heard: &dyn Fn(&str, &str),
    ) -> Vec<(String, String)> {
        let latest = self.latest_answers(id, question);
        let others = |pid: &str| -> String {
            let theirs: Vec<(String, String)> = latest
                .iter()
                .filter(|(p, _)| p != pid)
                .map(|(p, t)| (self.label_of(id, p), t.clone()))
                .collect();
            domain::exchange(&theirs)
        };
        let mut all = Vec::new();
        for batch in domain::batches(picked, pace) {
            let ids: Vec<String> = batch.iter().map(|p| p.id.clone()).collect();
            for (pid, answer) in self.ask_batch(id, question, &ids, Some(question), &others, false)
            {
                heard(&pid, &answer);
                all.push((pid, answer));
            }
        }
        all
    }

    /// The participants `names` reach, by id, in the council's turn order.
    ///
    /// # Errors
    /// No such council, or a name that is nobody in it.
    pub fn reach(&self, id: &str, names: &[String]) -> Result<Vec<String>, CouncilError> {
        self.with_council(id, |l| {
            domain::reached(
                &l.council.participants(),
                &Target::Named(names.to_vec()),
                &l.council.settings,
            )
            .map(|ps| ps.iter().map(|p| p.id.clone()).collect())
            .map_err(|n| CouncilError::Invalid(format!("no participant or group is called {n}")))
        })
    }

    /// Ask the participants `consult.to` names, by id, what `consult.text` says, as its pace and
    /// independence say, with one exchange after the first answers when it asks for one. Each
    /// answer is kept in the council and handed to `consult.heard` as it comes; `ended` once
    /// nothing more will come. Runs beside the council's own rounds, so several proposals are in
    /// flight at once; a participant still answers one message at a time. Answers the question's
    /// number.
    ///
    /// # Errors
    /// No such council, or a participant that is not in it.
    pub fn consult(&self, id: &str, consult: Consult) -> Result<usize, CouncilError> {
        let question = self.with_council(id, |l| {
            let everyone = l.council.participants();
            if let Some(unknown) = consult
                .to
                .iter()
                .find(|t| !everyone.iter().any(|p| p.id == **t && !p.left))
            {
                return Err(CouncilError::Invalid(format!(
                    "no participant {unknown} is in the council"
                )));
            }
            if !l.busy {
                l.stopping = false;
            }
            l.council.questions += 1;
            let question = l.council.questions;
            l.council.entries.push((
                Entry::Asked {
                    question,
                    by: consult.by.clone(),
                    action: consult.action,
                    to: consult.to.clone(),
                    text: consult.text.clone(),
                },
                now(),
            ));
            Ok(question)
        })?;
        self.keep(id);
        let me = self
            .me
            .upgrade()
            .ok_or_else(|| CouncilError::Store("the councils are closing".into()))?;
        let cid = id.to_owned();
        std::thread::spawn(move || me.consulted(&cid, question, &consult));
        Ok(question)
    }

    fn consulted(&self, id: &str, question: usize, consult: &Consult) {
        let Some(council) = self.lock().get(id).map(|l| l.council.clone()) else {
            consult.heard.ended();
            return;
        };
        let everyone = council.participants();
        let picked: Vec<&Participant> = consult
            .to
            .iter()
            .filter_map(|a| everyone.iter().find(|p| p.id == *a))
            .collect();
        let hide = consult.independent.then_some(question);
        let heard = |pid: &str, answer: &str| consult.heard.answer(pid, answer);
        for batch in domain::batches(&picked, consult.pace) {
            let ids: Vec<String> = batch.iter().map(|p| p.id.clone()).collect();
            for (pid, answer) in self.ask_batch(
                id,
                question,
                &ids,
                hide,
                &|_| consult.text.clone(),
                consult.independent,
            ) {
                heard(&pid, &answer);
            }
        }
        if consult.exchange && picked.len() > 1 && !self.stopping(id) {
            self.exchange(id, question, &picked, consult.pace, &heard);
        }
        self.keep(id);
        consult.heard.ended();
    }

    fn stopping(&self, id: &str) -> bool {
        self.lock().get(id).is_none_or(|l| l.stopping)
    }

    fn label_of(&self, id: &str, participant: &str) -> String {
        self.lock()
            .get(id)
            .map_or_else(|| participant.to_owned(), |l| l.council.label(participant))
    }

    /// Each participant's latest answer to `question`, in the council's order.
    fn latest_answers(&self, id: &str, question: usize) -> Vec<(String, String)> {
        let Some(council) = self.lock().get(id).map(|l| l.council.clone()) else {
            return Vec::new();
        };
        council
            .members
            .iter()
            .filter_map(|m| {
                council.entries.iter().rev().find_map(|(e, _)| match e {
                    Entry::Answered {
                        question: q,
                        participant,
                        text,
                        ..
                    } if *q == question && *participant == m.p.id => {
                        Some((m.p.id.clone(), text.clone()))
                    }
                    _ => None,
                })
            })
            .collect()
    }

    /// Read back every edit made during the round, as the verification setting says.
    fn verify_pending(&self, id: &str) {
        let pending = self
            .with_council(id, |l| Ok(std::mem::take(&mut l.to_verify)))
            .unwrap_or_default();
        for (editor, revision) in pending {
            let Some(council) = self.lock().get(id).map(|l| l.council.clone()) else {
                return;
            };
            let agreed = council
                .entries
                .iter()
                .rev()
                .find_map(|(e, _)| match e {
                    Entry::Decided { text, .. } | Entry::Asked { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            let everyone = council.participants();
            let who: Vec<String> = domain::verifiers(
                &everyone,
                &editor,
                &council.settings.verifying,
                &council.settings.turns,
            )
            .iter()
            .map(|p| p.id.clone())
            .collect();
            let asked = domain::verify(&revision, &agreed);
            for v in who {
                if let Some(report) = self.turn(id, &v, None, &asked) {
                    self.record(
                        id,
                        Entry::Verified {
                            participant: v,
                            revision: revision.clone(),
                            text: report,
                        },
                    );
                }
            }
        }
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
            .map(|l| (l.council.project.clone(), l.council.plan_key.clone()))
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

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl SessionTools for Councils {
    fn tools(&self, session: &str) -> Vec<Value> {
        let Some((_, _, edits)) = self.seat_of(session) else {
            return Vec::new();
        };
        let t = tools();
        let mut out = vec![json!({
            "name": t.read,
            "description": "Reads the council's plan: its text and the revision it is at. An edit names the revision it was made on.",
            "inputSchema": { "type": "object", "properties": {} },
        })];
        if edits {
            out.push(json!({
                "name": t.edit,
                "description": "Edits the council's plan. Each edit replaces text that occurs exactly once with new text, in order. Name the revision you read: an edit made on an older revision is refused with the plan as it now stands.",
                "inputSchema": { "type": "object", "properties": {
                    "revision": { "type": "string", "description": "The revision you read with the read tool." },
                    "edits": { "type": "array", "items": { "type": "object", "properties": {
                        "find": { "type": "string", "description": "Text that occurs exactly once in the plan." },
                        "replace": { "type": "string", "description": "What it becomes." },
                    }, "required": ["find", "replace"] } },
                }, "required": ["revision", "edits"] },
            }));
        }
        out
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
                .map(|l| (l.council.project.clone(), l.council.plan_key.clone()))?;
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
        let parsed: Option<Vec<Replace>> =
            args.get("edits").and_then(Value::as_array).map(|list| {
                list.iter()
                    .filter_map(|e| {
                        Some(Replace {
                            find: e.get("find")?.as_str()?.to_owned(),
                            replace: e.get("replace")?.as_str()?.to_owned(),
                        })
                    })
                    .collect()
            });
        let Some(edits) = parsed.filter(|e| !e.is_empty()) else {
            return Some(Err(
                "name the revision and at least one edit with find and replace".to_owned(),
            ));
        };
        Some(
            self.edit_plan(&id, &participant, revision, &edits)
                .map(|to| json!({ "revision": to })),
        )
    }
}
