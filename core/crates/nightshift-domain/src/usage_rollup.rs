//! Time and tokens added up from session lines: in all, by project, shift, model and teammate. A
//! figure no line reported stays `None`, which is not zero.

use std::cmp::Ordering;

use crate::session_spend::{Spend, UNNAMED};

/// Figures summed from sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totals {
    pub working_seconds: Option<u64>,
    pub paused_seconds: Option<u64>,
    /// Paused seconds by reason, in reason order.
    pub pauses: Vec<(String, u64)>,
    pub input: Option<u64>,
    pub cache_write: Option<u64>,
    pub cache_read: Option<u64>,
    pub output: Option<u64>,
    pub reasoning: Option<u64>,
}

fn add(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (None, None) => None,
        _ => Some(a.unwrap_or(0) + b.unwrap_or(0)),
    }
}

impl Totals {
    fn plus(&self, other: &Self) -> Self {
        let mut pauses = self.pauses.clone();
        for (reason, seconds) in &other.pauses {
            match pauses.iter_mut().find(|(r, _)| r == reason) {
                Some(slot) => slot.1 += seconds,
                None => pauses.push((reason.clone(), *seconds)),
            }
        }
        pauses.sort_by(|a, b| by_text(&a.0, &b.0));
        Self {
            working_seconds: add(self.working_seconds, other.working_seconds),
            paused_seconds: add(self.paused_seconds, other.paused_seconds),
            pauses,
            input: add(self.input, other.input),
            cache_write: add(self.cache_write, other.cache_write),
            cache_read: add(self.cache_read, other.cache_read),
            output: add(self.output, other.output),
            reasoning: add(self.reasoning, other.reasoning),
        }
    }

    /// One session's own figures; a pause with no reason still counts in the paused total.
    #[must_use]
    pub fn of(s: &Spend) -> Self {
        Self {
            working_seconds: s.working_seconds,
            paused_seconds: s.paused_seconds,
            pauses: match (s.paused_seconds, &s.pause_reason) {
                (Some(secs), Some(reason)) => vec![(reason.clone(), secs)],
                _ => Vec::new(),
            },
            input: s.input,
            cache_write: s.cache_write,
            cache_read: s.cache_read,
            output: s.output,
            reasoning: s.reasoning,
        }
    }
}

/// Text in the order a person reads a list: letters alike in any case, then by byte.
fn by_text(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// A session placed in the project, shift and teammate its records name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub project_id: String,
    pub project_name: String,
    pub shift: String,
    pub shift_id: String,
    pub shift_title: Option<String>,
    pub filed: bool,
    pub teammate: Option<String>,
    pub host: Option<String>,
    /// The connection of the host it ran on; `None` when its line names none.
    pub connection: Option<String>,
    pub model: Option<String>,
    pub started_at: Option<u64>,
    pub totals: Totals,
}

/// Where a shift's sessions belong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub project_id: String,
    pub project_name: String,
    /// The shift's name while it is live, which its sessions say.
    pub shift: String,
    /// Its id in the app, live or filed.
    pub shift_id: String,
    /// What its list is headed with, when it has one.
    pub shift_title: Option<String>,
    pub filed: bool,
    pub teammate: Option<String>,
}

/// The session in its place. A line may name the agent it was: its sessions are its shift's.
#[must_use]
pub fn place(s: &Spend, at: &Place) -> Placed {
    Placed {
        project_id: at.project_id.clone(),
        project_name: at.project_name.clone(),
        shift: at.shift.clone(),
        shift_id: at.shift_id.clone(),
        shift_title: at.shift_title.clone(),
        filed: at.filed,
        teammate: at.teammate.clone(),
        host: s.host.clone(),
        connection: s.connection.clone(),
        model: s.model.clone(),
        started_at: s.started_at,
        totals: Totals::of(s),
    }
}

/// A shift's usage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShiftTotals {
    pub project_id: String,
    pub shift: String,
    pub shift_id: String,
    pub shift_title: Option<String>,
    pub filed: bool,
    pub teammate: Option<String>,
    pub totals: Totals,
}

/// A model's usage on one connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelTotals {
    pub model: String,
    /// The host, when every session named one host.
    pub host: Option<String>,
    /// `None` for the sessions that name none, which ran on the host's default one.
    pub connection: Option<String>,
    pub totals: Totals,
}

/// Everything added up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overview {
    pub total: Totals,
    /// `(project id, name, totals)`, by name.
    pub by_project: Vec<(String, String, Totals)>,
    pub by_shift: Vec<ShiftTotals>,
    /// By model, each connection it ran on apart.
    pub by_model: Vec<ModelTotals>,
    /// By teammate, the sessions no teammate ran last.
    pub by_teammate: Vec<(Option<String>, Totals)>,
    /// Every model, project `(id, name)` and teammate of the period's sessions, before those filters
    /// narrow them.
    pub models: Vec<String>,
    pub projects: Vec<(String, String)>,
    pub teammates: Vec<String>,
}

/// The sessions added up. What sessions with no model spent is a row of its own, [`UNNAMED`], so the
/// models add up to the total; the models to choose from never name one no line did.
#[must_use]
pub fn roll_up(sessions: &[Placed]) -> Overview {
    let mut o = Overview {
        models: models_of(sessions),
        projects: projects_of(sessions),
        teammates: teammates_of(sessions),
        ..Overview::default()
    };
    let mut unassigned: Option<Totals> = None;
    let mut teammates: Vec<(String, Totals)> = Vec::new();
    for s in sessions {
        o.total = o.total.plus(&s.totals);
        add_project(&mut o, s);
        add_run(&mut o, s);
        add_model(&mut o, s.model.as_deref().unwrap_or(UNNAMED), s);
        match &s.teammate {
            None => unassigned = Some(unassigned.unwrap_or_default().plus(&s.totals)),
            Some(t) => add_teammate(&mut teammates, t, s),
        }
    }
    o.by_project
        .sort_by(|a, b| by_text(&a.1, &b.1).then_with(|| by_text(&a.0, &b.0)));
    o.by_shift.sort_by(|a, b| {
        by_text(&a.shift, &b.shift).then_with(|| by_text(&a.project_id, &b.project_id))
    });
    o.by_model
        .sort_by(|a, b| by_text(&a.model, &b.model).then_with(|| a.connection.cmp(&b.connection)));
    teammates.sort_by(|a, b| by_text(&a.0, &b.0));
    o.by_teammate = teammates
        .into_iter()
        .map(|(t, totals)| (Some(t), totals))
        .collect();
    o.by_teammate
        .extend(unassigned.map(|totals| (None, totals)));
    o
}

/// Adds a session to its project's totals; the project takes the session's name for it.
fn add_project(o: &mut Overview, s: &Placed) {
    match o
        .by_project
        .iter_mut()
        .find(|(id, _, _)| *id == s.project_id)
    {
        Some(p) => {
            p.1.clone_from(&s.project_name);
            p.2 = p.2.plus(&s.totals);
        }
        None => o.by_project.push((
            s.project_id.clone(),
            s.project_name.clone(),
            s.totals.clone(),
        )),
    }
}

/// Adds a session to its shift's totals. Two shifts may have had the same name.
fn add_run(o: &mut Overview, s: &Placed) {
    match o
        .by_shift
        .iter_mut()
        .find(|r| r.project_id == s.project_id && r.shift_id == s.shift_id)
    {
        Some(r) => r.totals = r.totals.plus(&s.totals),
        None => o.by_shift.push(ShiftTotals {
            project_id: s.project_id.clone(),
            shift: s.shift.clone(),
            shift_id: s.shift_id.clone(),
            shift_title: s.shift_title.clone(),
            filed: s.filed,
            teammate: s.teammate.clone(),
            totals: s.totals.clone(),
        }),
    }
}

/// Adds a session to its model's totals; the host stays only while every session names it.
fn add_model(o: &mut Overview, model: &str, s: &Placed) {
    match o
        .by_model
        .iter_mut()
        .find(|m| m.model == model && m.connection == s.connection)
    {
        Some(m) => {
            if m.host != s.host {
                m.host = None;
            }
            m.totals = m.totals.plus(&s.totals);
        }
        None => o.by_model.push(ModelTotals {
            model: model.to_owned(),
            host: s.host.clone(),
            connection: s.connection.clone(),
            totals: s.totals.clone(),
        }),
    }
}

/// Adds a session to its teammate's totals.
fn add_teammate(teammates: &mut Vec<(String, Totals)>, t: &str, s: &Placed) {
    match teammates.iter_mut().find(|(n, _)| n == t) {
        Some(slot) => slot.1 = slot.1.plus(&s.totals),
        None => teammates.push((t.to_owned(), s.totals.clone())),
    }
}

/// The models the sessions name, once each, in name order.
#[must_use]
pub fn models_of(sessions: &[Placed]) -> Vec<String> {
    let mut models: Vec<String> = sessions.iter().filter_map(|s| s.model.clone()).collect();
    models.sort_by(|a, b| by_text(a, b));
    models.dedup();
    models
}

/// The projects the sessions belong to, `(id, name)`, once each, in name order.
fn projects_of(sessions: &[Placed]) -> Vec<(String, String)> {
    let mut projects: Vec<(String, String)> = sessions
        .iter()
        .map(|s| (s.project_id.clone(), s.project_name.clone()))
        .collect();
    projects.sort_by(|a, b| by_text(&a.1, &b.1).then_with(|| by_text(&a.0, &b.0)));
    projects.dedup_by(|a, b| a.0 == b.0);
    projects
}

/// The people who started the sessions' shifts, once each, in name order.
fn teammates_of(sessions: &[Placed]) -> Vec<String> {
    let mut teammates: Vec<String> = sessions.iter().filter_map(|s| s.teammate.clone()).collect();
    teammates.sort_by(|a, b| by_text(a, b));
    teammates.dedup();
    teammates
}

/// Which sessions a view counts: those that started from `from` up to, not including, `to`, on
/// one of `models`, in one of `projects` (by id), of a shift one of `teammates` started. A bound or
/// list left out narrows nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub from: Option<u64>,
    pub to: Option<u64>,
    pub models: Vec<String>,
    pub projects: Vec<String>,
    pub teammates: Vec<String>,
}

fn in_period(s: &Placed, f: &Filter) -> bool {
    if f.from.is_none() && f.to.is_none() {
        return true;
    }
    s.started_at
        .is_some_and(|at| f.from.is_none_or(|from| at >= from) && f.to.is_none_or(|to| at < to))
}

/// Whether the filter keeps the session's model, project and teammate.
fn wanted(s: &Placed, f: &Filter) -> bool {
    let named = |list: &[String], value: Option<&String>| {
        list.is_empty() || value.is_some_and(|v| list.contains(v))
    };
    named(&f.models, s.model.as_ref())
        && named(&f.projects, Some(&s.project_id))
        && named(&f.teammates, s.teammate.as_ref())
}

/// The usage of the sessions `filter` keeps; the lists of models, projects and teammates are the
/// period's, so a filter never hides the others to choose from.
#[must_use]
pub fn roll_up_filtered(sessions: &[Placed], filter: &Filter) -> Overview {
    let period: Vec<Placed> = sessions
        .iter()
        .filter(|s| in_period(s, filter))
        .cloned()
        .collect();
    let kept: Vec<Placed> = period
        .iter()
        .filter(|s| wanted(s, filter))
        .cloned()
        .collect();
    Overview {
        models: models_of(&period),
        projects: projects_of(&period),
        teammates: teammates_of(&period),
        ..roll_up(&kept)
    }
}

#[cfg(test)]
mod tests {
    use super::{place, roll_up_filtered, Filter, Place};
    use crate::session_spend::parse;

    fn session(line: &str, run: &str, teammate: Option<&str>) -> super::Placed {
        let at = Place {
            project_id: "p".into(),
            project_name: "harbor".into(),
            shift: run.into(),
            shift_id: run.into(),
            shift_title: None,
            filed: false,
            teammate: teammate.map(str::to_owned),
        };
        place(&parse(line).unwrap(), &at)
    }

    #[test]
    fn sessions_add_up_and_a_model_filter_keeps_the_periods_models() {
        let a = session("a 1796148000 1796149800 1800 500 200 ticked paused=60 why=usage-limit host=claude/haiku", "x", Some("mina"));
        let b = session(
            "b 1796150000 1796151000 1000 - 100 ticked host=codex/gpt",
            "x",
            None,
        );
        let all = roll_up_filtered(&[a.clone(), b.clone()], &Filter::default());
        assert_eq!(
            (all.total.working_seconds, all.total.input, all.total.output),
            (Some(2800), Some(500), Some(300))
        );
        assert_eq!(all.total.pauses, [("usage-limit".to_owned(), 60)]);
        assert_eq!(
            all.by_teammate
                .iter()
                .map(|(t, _)| t.clone())
                .collect::<Vec<_>>(),
            [Some("mina".to_owned()), None]
        );
        let only = roll_up_filtered(
            &[a, b],
            &Filter {
                models: vec!["gpt".into()],
                ..Filter::default()
            },
        );
        assert_eq!(only.total.working_seconds, Some(1000));
        assert_eq!(only.models, ["gpt", "haiku"]);
        assert_eq!(only.by_model.len(), 1);
        let hers = roll_up_filtered(
            &[
                session(
                    "a 1796148000 1796149800 1800 500 200 ticked host=claude/haiku",
                    "x",
                    Some("mina"),
                ),
                session(
                    "b 1796150000 1796151000 1000 - 100 ticked host=codex/gpt",
                    "y",
                    Some("jules"),
                ),
            ],
            &Filter {
                teammates: vec!["mina".into()],
                projects: vec!["p".into()],
                ..Filter::default()
            },
        );
        assert_eq!(hers.total.working_seconds, Some(1800));
        assert_eq!(hers.teammates, ["jules", "mina"]);
    }

    #[test]
    fn a_message_no_model_wrote_names_no_model() {
        let of = |host: &str| {
            session(
                &format!("a 1796148000 1796149800 1800 500 200 ticked host={host}"),
                "x",
                None,
            )
            .model
        };
        assert_eq!(of("claude/<synthetic>"), None);
        assert_eq!(
            of("claude/<synthetic>+claude/haiku").as_deref(),
            Some("haiku")
        );
        assert_eq!(
            of("claude/opus+claude/haiku").as_deref(),
            Some("claude/opus+claude/haiku")
        );
    }
}
