//! Delegations: what the person lets a representative do for them, and what that decides for one
//! call. Nothing is delegated by default, so an agent's write waits for the person; a delegation
//! narrows to a representative, projects, sessions and actions, lasts until it ends or is revoked,
//! and is weighed again every time a call would run. Only the person grants one: nothing here reads
//! a role, a vote or a record's text as a grant.

use serde_json::{json, Map, Value};

use crate::calendar::utc_epoch;

/// How far a delegation goes, narrowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Guidance only: reads and moves the screen, changes nothing.
    Read,
    /// Each change is drafted for the person to send.
    Draft,
    /// Each change waits for the person's approval.
    Approve,
    /// Changes run; one that cannot be undone runs only where the delegation covers those too.
    Execute,
}

impl Level {
    /// Every level, narrowest first.
    pub const ALL: [Self; 4] = [Self::Read, Self::Draft, Self::Approve, Self::Execute];

    /// The contract's key for the level.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Draft => "draft",
            Self::Approve => "approve",
            Self::Execute => "execute",
        }
    }

    /// The level its contract key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.key() == key)
    }
}

/// What the delegations decide for one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authority {
    Run,
    Ask,
    Draft,
    Refuse,
}

impl Authority {
    /// Every answer, as the contract orders them.
    pub const ALL: [Self; 4] = [Self::Run, Self::Ask, Self::Draft, Self::Refuse];

    /// The contract's key for the answer.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Ask => "ask",
            Self::Draft => "draft",
            Self::Refuse => "refuse",
        }
    }
}

/// How a catalog action changes things.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Read,
    Navigate,
    Preference,
    Write,
    Destructive,
}

impl ActionKind {
    /// Every kind, as the catalog contract orders them.
    pub const ALL: [Self; 5] = [
        Self::Read,
        Self::Navigate,
        Self::Preference,
        Self::Write,
        Self::Destructive,
    ];

    /// The catalog contract's key for the kind.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Navigate => "navigate",
            Self::Preference => "preference",
            Self::Write => "write",
            Self::Destructive => "destructive",
        }
    }

    /// The kind its contract key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

    /// Whether the action changes records, so a delegation's level decides it.
    fn changes_records(self) -> bool {
        matches!(self, Self::Write | Self::Destructive)
    }
}

/// Which of an agent's changes the person is asked about before they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AskBefore {
    /// Every change to a record.
    #[default]
    Writes,
    /// Only what cannot simply be undone, or starts or stops a shift.
    Destructive,
    /// None: every change runs.
    Never,
}

impl AskBefore {
    /// Every choice, as the catalog contract orders them.
    pub const ALL: [Self; 3] = [Self::Writes, Self::Destructive, Self::Never];

    /// The catalog contract's key for the choice.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Writes => "writes",
            Self::Destructive => "destructive",
            Self::Never => "never",
        }
    }

    /// The choice its contract key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.key() == key)
    }

    /// Whether the person is asked before an action of `kind`; `moves_shift` says it starts or
    /// stops a shift. A kind that is not known is weighed as one that cannot be undone.
    #[must_use]
    pub fn asks(self, kind: Option<ActionKind>, moves_shift: bool) -> bool {
        let changes = kind.is_none_or(ActionKind::changes_records);
        let lasting = moves_shift || matches!(kind, None | Some(ActionKind::Destructive));
        match self {
            Self::Never => false,
            Self::Destructive => changes && lasting,
            Self::Writes => changes,
        }
    }
}

/// One delegation, as the person granted and last changed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delegation {
    pub id: String,
    /// The character it is for; `None` for the assistant with no character.
    pub representative: Option<String>,
    /// The projects it covers; empty is every project.
    pub projects: Vec<String>,
    /// The catalog actions it covers; empty is every action its level allows.
    pub actions: Vec<String>,
    /// The conversations it may change, such as by writing into them; empty is every one in its
    /// projects. A call that touches no conversation is not limited by them.
    pub sessions: Vec<String>,
    /// The conversation whose agent it is for, and with which it ends; `None` is any.
    pub conversation: Option<String>,
    /// Whether it may answer the owner's decisions.
    pub decisions: bool,
    /// Whether at the level that runs changes it also runs one that cannot be undone.
    pub irreversible: bool,
    pub level: Level,
    /// When it ends, a UTC moment; `None` lasts until revoked.
    pub until: Option<String>,
    pub created_at: String,
    /// When the person revoked it; a revoked delegation is kept and grants nothing.
    pub revoked_at: Option<String>,
}

fn refused(field: &str, why: &str) -> String {
    format!("{field} {why}")
}

fn texts(field: &str, v: &Value) -> Result<Vec<String>, String> {
    v.as_array()
        .and_then(|all| {
            all.iter()
                .map(|s| s.as_str().filter(|s| !s.is_empty()).map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| refused(field, "must be a list of ids, none of them empty"))
}

fn optional_text(field: &str, v: &Value) -> Result<Option<String>, String> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) if !s.is_empty() => Ok(Some(s.clone())),
        _ => Err(refused(field, "must be an id or null")),
    }
}

fn switch(field: &str, v: &Value) -> Result<bool, String> {
    v.as_bool()
        .ok_or_else(|| refused(field, "must be true or false"))
}

impl Delegation {
    /// A delegation granted from `change` under `id` at `at`, `now` being UNIX seconds. Its
    /// level is required; every other field defaults to the narrowest reading: no character,
    /// every project, action and session, no decisions, nothing that cannot be undone, no end.
    ///
    /// # Errors
    /// No level, a field that is not one or cannot take its value, or an end already past.
    pub fn grant(id: &str, at: &str, change: &Value, now: i64) -> Result<Self, String> {
        let level = change
            .get("level")
            .and_then(Value::as_str)
            .and_then(Level::from_key)
            .ok_or_else(|| refused("level", &format!("is required: {}", level_choices())))?;
        Self {
            id: id.to_owned(),
            representative: None,
            projects: Vec::new(),
            actions: Vec::new(),
            sessions: Vec::new(),
            conversation: None,
            decisions: false,
            irreversible: false,
            level,
            until: None,
            created_at: at.to_owned(),
            revoked_at: None,
        }
        .with(change, now)
    }

    /// This delegation with each field `change` names set, and the rest as they are.
    ///
    /// # Errors
    /// It is revoked, or a field is not one, cannot take its value, or ends it in the past.
    pub fn changed(&self, change: &Value, now: i64) -> Result<Self, String> {
        if self.revoked_at.is_some() {
            return Err(format!(
                "the delegation {} is revoked; grant a new one instead",
                self.id
            ));
        }
        self.clone().with(change, now)
    }

    fn with(mut self, change: &Value, now: i64) -> Result<Self, String> {
        let fields = change
            .as_object()
            .ok_or_else(|| "a delegation change is an object".to_owned())?;
        for (key, v) in fields {
            match key.as_str() {
                "representative" => self.representative = optional_text(key, v)?,
                "projects" => self.projects = texts(key, v)?,
                "actions" => self.actions = texts(key, v)?,
                "sessions" => self.sessions = texts(key, v)?,
                "conversation" => self.conversation = optional_text(key, v)?,
                "decisions" => self.decisions = switch(key, v)?,
                "irreversible" => self.irreversible = switch(key, v)?,
                "level" => {
                    self.level = v
                        .as_str()
                        .and_then(Level::from_key)
                        .ok_or_else(|| refused(key, &level_choices()))?;
                }
                "until" => {
                    self.until = match v {
                        Value::Null => None,
                        Value::String(s) => match utc_epoch(s) {
                            Some(end) if end > now => Some(s.clone()),
                            Some(_) => return Err(refused(key, "is already past")),
                            None => {
                                return Err(refused(
                                    key,
                                    "must be a UTC time such as 2026-12-31T18:00:00Z, or null",
                                ))
                            }
                        },
                        _ => return Err(refused(key, "must be a UTC time or null")),
                    };
                }
                other => return Err(format!("{other} is not a field of a delegation")),
            }
        }
        Ok(self)
    }

    /// This delegation revoked at `at`; one already revoked keeps when it was.
    #[must_use]
    pub fn revoked(&self, at: &str) -> Self {
        let mut out = self.clone();
        out.revoked_at.get_or_insert_with(|| at.to_owned());
        out
    }

    /// Whether it grants anything at `now`: not revoked and not ended.
    #[must_use]
    pub fn in_force(&self, now: i64) -> bool {
        self.revoked_at.is_none()
            && self
                .until
                .as_deref()
                .is_none_or(|u| utc_epoch(u).is_some_and(|end| end > now))
    }

    /// Whether it covers `request` at `now`; `decision` says the action answers a decision.
    #[must_use]
    pub fn covers(&self, request: &Request, decision: bool, now: i64) -> bool {
        let within = |list: &[String], id: Option<&str>| {
            list.is_empty() || id.is_some_and(|i| list.iter().any(|l| l == i))
        };
        let conversations = self.sessions.is_empty()
            || request
                .session_ids
                .iter()
                .all(|id| self.sessions.contains(id));
        self.in_force(now)
            && self.representative == request.representative
            && within(&self.projects, request.project_id.as_deref())
            && conversations
            && within(&self.actions, Some(&request.action))
            && (self.conversation.is_none() || self.conversation == request.conversation)
            && (!decision || self.decisions)
    }

    /// How narrowly it is scoped: one for each of its projects, sessions and actions it narrows,
    /// and one for a single conversation.
    fn narrowed(&self) -> usize {
        [&self.projects, &self.sessions, &self.actions]
            .iter()
            .filter(|l| !l.is_empty())
            .count()
            + usize::from(self.conversation.is_some())
    }

    /// The delegation as the app contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id, "representative": self.representative, "projects": self.projects,
            "actions": self.actions, "sessions": self.sessions, "conversation": self.conversation, "decisions": self.decisions,
            "irreversible": self.irreversible,
            "level": self.level.key(), "until": self.until, "createdAt": self.created_at,
            "revokedAt": self.revoked_at,
        })
    }

    /// A delegation from its kept record. An end kept from before is read as it was, past or not.
    ///
    /// # Errors
    /// The record lacks its id or when it was made, or a field cannot be read, by its name.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let id = text("id").ok_or_else(|| "a delegation's record lacks its id".to_owned())?;
        let at = text("createdAt")
            .ok_or_else(|| format!("the delegation {id} lacks when it was granted"))?;
        let rest: Map<String, Value> = v
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, _)| !matches!(k.as_str(), "id" | "createdAt" | "revokedAt" | "until"))
            .map(|(k, f)| (k.clone(), f.clone()))
            .collect();
        let mut kept = Self::grant(&id, &at, &Value::Object(rest), i64::MIN)
            .map_err(|e| format!("the delegation {id}: {e}"))?;
        kept.until = text("until");
        kept.revoked_at = text("revokedAt");
        Ok(kept)
    }
}

fn level_choices() -> String {
    format!("one of {}", Level::ALL.map(Level::key).join(", "))
}

/// One call to decide: who acts, which action, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub representative: Option<String>,
    pub action: String,
    pub project_id: Option<String>,
    /// The conversations the call changes: the open one its action is on, and each one it names.
    pub session_ids: Vec<String>,
    /// The conversation whose agent makes the call.
    pub conversation: Option<String>,
}

impl Request {
    /// A request as the contract's `AuthorityRequest` shapes it.
    ///
    /// # Errors
    /// No action, or a field that is neither an id nor null, by its name.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let field = |k: &str| optional_text(k, v.get(k).unwrap_or(&Value::Null));
        Ok(Self {
            representative: field("representative")?,
            action: field("action")?.ok_or_else(|| refused("action", "is required"))?,
            project_id: field("projectId")?,
            session_ids: v
                .get("sessionIds")
                .map_or_else(|| Ok(Vec::new()), |ids| texts("sessionIds", ids))?,
            conversation: field("conversation")?,
        })
    }
}

/// What the delegations decided, the one that decided it, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub authority: Authority,
    pub delegation: Option<String>,
    pub reason: String,
}

impl Answer {
    /// This answer in a conversation that asks as `mode` says: a change it does not ask about runs
    /// instead of waiting. What a delegation refuses or only drafts stays so.
    #[must_use]
    pub fn in_mode(self, mode: AskBefore, kind: Option<ActionKind>, moves_shift: bool) -> Self {
        if self.authority != Authority::Ask || mode.asks(kind, moves_shift) {
            return self;
        }
        Self {
            authority: Authority::Run,
            delegation: None,
            reason: "the person lets this conversation make such a change without asking"
                .to_owned(),
        }
    }

    /// As the contract's `AuthorityAnswer` shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "authority": self.authority.key(), "delegation": self.delegation, "reason": self.reason })
    }
}

/// What a call gets when no delegation covers it, as it did before delegations: a read, a move
/// of the screen or a preference runs, and a change waits for the person.
fn undelegated(request: &Request, kind: Option<ActionKind>) -> Answer {
    match kind {
        Some(k) if !k.changes_records() => Answer {
            authority: Authority::Run,
            delegation: None,
            reason: format!("{} only reads or moves the screen", request.action),
        },
        _ => Answer {
            authority: Authority::Ask,
            delegation: None,
            reason: format!(
                "no delegation covers {} for this representative here, so the person is asked",
                request.action
            ),
        },
    }
}

/// What `delegations` decide for `request` at `now`, UNIX seconds. `kind` is the action's kind,
/// `None` when it is not known, which is weighed as one that cannot be undone; `decision` says the
/// action answers one of the owner's decisions.
///
/// The covering delegation scoped most narrowly decides, and of those equally narrow, the one with
/// the narrower level. A read or a move of the screen runs at every level; a change is refused at
/// `read`, drafted at `draft`, asked at `approve` and run at `execute`. A change that cannot be undone
/// is asked at `execute` too, unless the delegation covers those; one of a kind not known is always
/// asked.
#[must_use]
pub fn decide(
    delegations: &[Delegation],
    request: &Request,
    kind: Option<ActionKind>,
    decision: bool,
    now: i64,
) -> Answer {
    let Some(d) = delegations
        .iter()
        .filter(|d| d.covers(request, decision, now))
        .max_by(|a, b| {
            a.narrowed()
                .cmp(&b.narrowed())
                .then_with(|| b.level.cmp(&a.level))
        })
    else {
        return undelegated(request, kind);
    };
    if kind.is_some_and(|k| !k.changes_records()) {
        return Answer {
            delegation: Some(d.id.clone()),
            ..undelegated(request, kind)
        };
    }
    let runs = match kind {
        Some(ActionKind::Destructive) => d.irreversible,
        other => other.is_some(),
    };
    let (authority, why) = match d.level {
        Level::Read => (Authority::Refuse, "allows guidance only"),
        Level::Draft => (Authority::Draft, "drafts changes for the person to send"),
        Level::Approve => (Authority::Ask, "asks the person before each change"),
        Level::Execute if !runs => (
            Authority::Ask,
            "asks the person before a change that cannot be undone",
        ),
        Level::Execute => (Authority::Run, "runs this change for the person"),
    };
    Answer {
        authority,
        delegation: Some(d.id.clone()),
        reason: format!("the delegation {} {why}: {}", d.id, request.action),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_765_000_000;

    fn granted(id: &str, change: &Value) -> Delegation {
        Delegation::grant(id, "2026-12-13T10:00:00.000Z", change, NOW).expect("granted")
    }

    fn request(action: &str) -> Request {
        Request {
            representative: Some("ada".into()),
            action: action.into(),
            project_id: Some("p1".into()),
            session_ids: vec!["s1".into()],
            conversation: Some("c1".into()),
        }
    }

    #[test]
    fn one_for_a_conversation_covers_that_one_alone_and_never_what_cannot_be_undone() {
        let here = granted(
            "d1",
            &json!({ "representative": "ada", "projects": ["p1"], "actions": ["decision.label"], "conversation": "c1", "level": "execute" }),
        );
        let asks = granted(
            "d2",
            &json!({ "representative": "ada", "projects": ["p1"], "actions": ["decision.label"], "level": "approve" }),
        );
        let all = [here, asks];
        let r = request("decision.label");
        assert_eq!(
            decided(&all, &r, ActionKind::Write),
            (Authority::Run, Some("d1".into()))
        );
        assert_eq!(decided(&all, &r, ActionKind::Destructive).0, Authority::Ask);
        for other in [
            Request {
                conversation: Some("c2".into()),
                ..r.clone()
            },
            Request {
                conversation: None,
                ..r.clone()
            },
        ] {
            assert_eq!(
                decided(&all, &other, ActionKind::Write),
                (Authority::Ask, Some("d2".into()))
            );
        }
        let elsewhere = Request {
            project_id: Some("p2".into()),
            ..r
        };
        assert_eq!(
            decided(&all, &elsewhere, ActionKind::Write),
            (Authority::Ask, None)
        );
    }

    fn decided(all: &[Delegation], r: &Request, kind: ActionKind) -> (Authority, Option<String>) {
        let a = decide(all, r, Some(kind), false, NOW);
        (a.authority, a.delegation)
    }

    #[test]
    fn with_no_delegation_reads_run_and_changes_are_asked() {
        let r = request("runs.stop");
        for (kind, want) in [
            (ActionKind::Read, Authority::Run),
            (ActionKind::Navigate, Authority::Run),
            (ActionKind::Preference, Authority::Run),
            (ActionKind::Write, Authority::Ask),
            (ActionKind::Destructive, Authority::Ask),
        ] {
            assert_eq!(decided(&[], &r, kind), (want, None), "{kind:?}");
        }
        assert_eq!(decide(&[], &r, None, false, NOW).authority, Authority::Ask);
    }

    #[test]
    fn each_level_decides_reads_writes_and_what_cannot_be_undone() {
        let r = request("runs.stop");
        let table = [
            (
                Level::Read,
                [
                    Authority::Run,
                    Authority::Run,
                    Authority::Refuse,
                    Authority::Refuse,
                ],
            ),
            (
                Level::Draft,
                [
                    Authority::Run,
                    Authority::Run,
                    Authority::Draft,
                    Authority::Draft,
                ],
            ),
            (
                Level::Approve,
                [
                    Authority::Run,
                    Authority::Run,
                    Authority::Ask,
                    Authority::Ask,
                ],
            ),
            (
                Level::Execute,
                [
                    Authority::Run,
                    Authority::Run,
                    Authority::Run,
                    Authority::Ask,
                ],
            ),
        ];
        for (level, wants) in table {
            let d = granted(
                "d1",
                &json!({ "representative": "ada", "level": level.key() }),
            );
            for (kind, want) in [
                ActionKind::Read,
                ActionKind::Navigate,
                ActionKind::Write,
                ActionKind::Destructive,
            ]
            .into_iter()
            .zip(wants)
            {
                assert_eq!(
                    decided(std::slice::from_ref(&d), &r, kind),
                    (want, Some("d1".to_owned())),
                    "{level:?} {kind:?}"
                );
            }
        }
    }

    #[test]
    fn a_delegation_covers_only_its_representative_projects_sessions_and_actions() {
        let d = granted(
            "d1",
            &json!({ "representative": "ada", "projects": ["p1"], "sessions": ["s1"], "actions": ["runs.stop"], "level": "execute" }),
        );
        let all = [d];
        let run = |r: &Request| decided(&all, r, ActionKind::Write).0;
        assert_eq!(run(&request("runs.stop")), Authority::Run);
        for other in [
            Request {
                representative: Some("bea".into()),
                ..request("runs.stop")
            },
            Request {
                representative: None,
                ..request("runs.stop")
            },
            Request {
                project_id: Some("p2".into()),
                ..request("runs.stop")
            },
            Request {
                project_id: None,
                ..request("runs.stop")
            },
            Request {
                session_ids: vec!["s2".into()],
                ..request("runs.stop")
            },
            request("plan.start"),
        ] {
            assert_eq!(run(&other), Authority::Ask, "{other:?}");
        }
    }

    #[test]
    fn the_conversations_picked_limit_only_what_changes_a_conversation() {
        let d = granted(
            "d1",
            &json!({ "representative": "ada", "projects": ["p1"], "sessions": ["s1"], "level": "execute" }),
        );
        let all = [d];
        let run = |ids: &[&str], project: &str| {
            let r = Request {
                session_ids: ids.iter().map(|&id| id.to_owned()).collect(),
                project_id: Some(project.into()),
                ..request("plan.change-item")
            };
            decided(&all, &r, ActionKind::Write).0
        };
        assert_eq!(
            run(&[], "p1"),
            Authority::Run,
            "a plan is in no conversation"
        );
        assert_eq!(run(&[], "p2"), Authority::Ask, "another project");
        assert_eq!(run(&["s1"], "p1"), Authority::Run);
        assert_eq!(run(&["s2"], "p1"), Authority::Ask);
        assert_eq!(
            run(&["s1", "s2"], "p1"),
            Authority::Ask,
            "one is not picked"
        );
    }

    #[test]
    fn what_cannot_be_undone_runs_only_where_the_person_said_so() {
        let change = |on: bool, level: Level| {
            granted(
                "d1",
                &json!({ "representative": "ada", "projects": ["p1"], "actions": ["drafts.drop"], "irreversible": on, "level": level.key() }),
            )
        };
        let r = request("drafts.drop");
        let asked = |d: Delegation, r: &Request, kind: Option<ActionKind>| {
            decide(&[d], r, kind, false, NOW).authority
        };
        let lasting = Some(ActionKind::Destructive);
        assert_eq!(
            asked(change(false, Level::Execute), &r, lasting),
            Authority::Ask
        );
        assert_eq!(
            asked(change(true, Level::Execute), &r, lasting),
            Authority::Run
        );
        assert_eq!(
            asked(change(true, Level::Approve), &r, lasting),
            Authority::Ask
        );
        assert_eq!(
            asked(change(true, Level::Execute), &r, None),
            Authority::Ask
        );
        let elsewhere = Request {
            project_id: Some("p2".into()),
            ..r.clone()
        };
        assert_eq!(
            asked(change(true, Level::Execute), &elsewhere, lasting),
            Authority::Ask
        );
        assert_eq!(
            asked(
                change(true, Level::Execute),
                &request("plan.delete"),
                lasting
            ),
            Authority::Ask
        );
        let mut before = change(false, Level::Execute).to_json();
        before
            .as_object_mut()
            .expect("an object")
            .remove("irreversible");
        assert!(
            !Delegation::from_json(&before)
                .expect("a kept record")
                .irreversible
        );
    }

    #[test]
    fn an_ended_or_revoked_delegation_covers_nothing() {
        let lasting = granted(
            "d1",
            &json!({ "representative": "ada", "level": "execute", "until": "2027-01-15T08:00:00Z" }),
        );
        let end = utc_epoch("2027-01-15T08:00:00Z").expect("a moment");
        let r = request("runs.stop");
        let at = |d: &Delegation, now: i64| {
            decide(
                std::slice::from_ref(d),
                &r,
                Some(ActionKind::Write),
                false,
                now,
            )
            .authority
        };
        assert_eq!(at(&lasting, end - 1), Authority::Run);
        assert_eq!(at(&lasting, end), Authority::Ask);
        let revoked = lasting.revoked("2026-12-13T11:00:00.000Z");
        assert_eq!(at(&revoked, NOW), Authority::Ask);
        assert_eq!(
            revoked.revoked("2026-12-14T00:00:00.000Z").revoked_at,
            revoked.revoked_at
        );
        assert!(revoked.changed(&json!({ "level": "read" }), NOW).is_err());
        assert!(Delegation::grant(
            "d2",
            "x",
            &json!({ "level": "read", "until": "2020-01-01T00:00:00Z" }),
            NOW
        )
        .is_err());
    }

    #[test]
    fn a_decision_is_covered_only_by_a_delegation_that_takes_decisions() {
        let r = request("decision.answer");
        let without = granted(
            "d1",
            &json!({ "representative": "ada", "level": "execute" }),
        );
        let with = granted(
            "d2",
            &json!({ "representative": "ada", "level": "execute", "decisions": true }),
        );
        let answer = |all: &[Delegation]| {
            let a = decide(all, &r, Some(ActionKind::Write), true, NOW);
            (a.authority, a.delegation)
        };
        assert_eq!(
            answer(std::slice::from_ref(&without)),
            (Authority::Ask, None)
        );
        assert_eq!(
            answer(&[without, with]),
            (Authority::Run, Some("d2".to_owned()))
        );
    }

    #[test]
    fn the_most_narrowly_scoped_delegation_wins_and_a_tie_goes_to_the_narrower_level() {
        let broad = granted(
            "broad",
            &json!({ "representative": "ada", "level": "execute" }),
        );
        let narrow = granted(
            "narrow",
            &json!({ "representative": "ada", "projects": ["p1"], "level": "draft" }),
        );
        let r = request("runs.stop");
        assert_eq!(
            decided(&[broad.clone(), narrow], &r, ActionKind::Write),
            (Authority::Draft, Some("narrow".to_owned()))
        );
        let peer = granted(
            "peer",
            &json!({ "representative": "ada", "level": "approve" }),
        );
        assert_eq!(
            decided(&[broad, peer], &r, ActionKind::Write),
            (Authority::Ask, Some("peer".to_owned()))
        );
    }

    #[test]
    fn a_kept_record_reads_back_whole_and_a_change_checks_its_fields() {
        let d = granted(
            "d1",
            &json!({ "representative": "ada", "projects": ["p1"], "actions": ["runs.stop"], "sessions": ["s1"], "decisions": true, "level": "approve", "until": "2027-01-15T08:00:00Z" }),
        )
        .revoked("2026-12-14T00:00:00.000Z");
        assert_eq!(Delegation::from_json(&d.to_json()), Ok(d));
        let fresh = granted("d2", &json!({ "level": "read" }));
        for wrong in [
            json!({ "level": "everything" }),
            json!({ "projects": "p1" }),
            json!({ "projects": [""] }),
            json!({ "decisions": "yes" }),
            json!({ "irreversible": "yes" }),
            json!({ "until": "tomorrow" }),
            json!({ "role": "admin" }),
        ] {
            assert!(fresh.changed(&wrong, NOW).is_err(), "{wrong}");
        }
        assert!(Delegation::grant("d3", "x", &json!({}), NOW).is_err());
    }
}
