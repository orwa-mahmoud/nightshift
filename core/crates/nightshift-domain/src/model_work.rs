//! What each model did on a shift: how long it worked and what it read and wrote, apart for the run
//! itself, the subagents of its conversations and the agents noticed beside them.

use crate::helpers::{Helper, Noticed};
use crate::session_spend::{by_model, dedupe, newest, parse, whole, RanOn, Spend};
use crate::shift_records::{Model, Tokens};
use crate::usage_read::STAND_IN_MODEL;

/// Who ran the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    /// The shift's Coordinator, or the agent the figures are of.
    Own,
    /// Subagents of a conversation of the shift. What they used stands with that conversation's own.
    Subagent,
    /// Agents that Nightshift noticed or was told of, and did not start.
    Helper,
}

impl Ran {
    pub const ALL: [Self; 3] = [Self::Own, Self::Subagent, Self::Helper];

    /// The contract's key for it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Subagent => "subagent",
            Self::Helper => "helper",
        }
    }
}

/// What one model did in one of those parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelWork {
    pub ran: Ran,
    /// Empty when the records name none.
    pub host: String,
    /// The connection of the host; `None` for its default one, and when it ran on several.
    pub connection: Option<String>,
    /// `None` when the records name none.
    pub model: Option<String>,
    /// How many agents it was; the run itself is one.
    pub agents: u64,
    /// The seconds they worked, added up; 0 when nobody told.
    pub seconds: u64,
    pub tokens: Tokens,
    /// Tokens whose program told only how many they were in all.
    pub unsplit: u64,
    /// How many of the agents told no tokens.
    pub untold: u64,
    /// How many of the agents have no time on record.
    pub untimed: u64,
}

impl ModelWork {
    fn new(ran: Ran, host: &str, model: Option<&str>) -> Self {
        Self {
            ran,
            host: host.to_owned(),
            connection: None,
            model: model.filter(|m| !m.is_empty()).map(str::to_owned),
            agents: 0,
            seconds: 0,
            tokens: Tokens::default(),
            unsplit: 0,
            untold: 0,
            untimed: 0,
        }
    }

    fn is_on(&self, host: &str, model: Option<&str>) -> bool {
        self.host == host && self.model.as_deref() == model
    }
}

/// The figure models are told apart by, where one session names several: the most written.
fn heaviest<'a>(rows: impl Iterator<Item = &'a mut ModelWork>) -> Option<&'a mut ModelWork> {
    rows.max_by_key(|row| (row.tokens.output, row.tokens.whole()))
}

/// Every host and model a session names.
fn models_of(session: &Spend) -> Vec<Model> {
    if let Some(host) = &session.host {
        return vec![(host.clone(), session.model.clone().unwrap_or_default())];
    }
    let named = session.model.as_deref().unwrap_or_default().split('+');
    named
        .filter_map(|one| one.split_once('/'))
        .map(|(host, model)| (host.to_owned(), model.to_owned()))
        .collect()
}

/// The row a session's time belongs to. One that names several models worked on them together, and
/// is the time of the one that wrote the most.
fn row_of<'a>(rows: &'a mut Vec<ModelWork>, session: &Spend) -> &'a mut ModelWork {
    let named = models_of(session);
    let is_named = |row: &ModelWork| {
        named.is_empty()
            || named.iter().any(|(host, model)| {
                row.host == *host && (model.is_empty() || row.model.as_deref() == Some(model))
            })
    };
    if !rows.iter().any(is_named) {
        let (host, model) = named.first().cloned().unwrap_or_default();
        rows.push(ModelWork::new(Ran::Own, &host, Some(&model)));
        let at = rows.len() - 1;
        return &mut rows[at];
    }
    let at = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| is_named(row))
        .max_by_key(|(_, row)| (row.tokens.output, row.tokens.whole()))
        .map_or(0, |(at, _)| at);
    &mut rows[at]
}

/// What the run itself did on each model: its usage `segments`, and the session `lines` that are its
/// own. What it worked `beside` them, seconds that no line holds, is the time of the model that wrote
/// the most, or of `worker` when no model wrote anything.
#[must_use]
pub fn of_run(
    segments: &[String],
    lines: &[&str],
    beside: u64,
    worker: &[Model],
) -> Vec<ModelWork> {
    let mut rows: Vec<ModelWork> = by_model(segments, lines)
        .into_iter()
        .map(|((host, model), tokens)| ModelWork {
            tokens,
            ..ModelWork::new(Ran::Own, &host, Some(&model))
        })
        .collect();
    let counted = rows
        .iter()
        .fold(Tokens::default(), |sum, row| sum.plus(row.tokens));
    // An item it took over brings sessions that its own segments never held.
    let mut more = whole(segments, lines).spent_since(counted);
    for session in dedupe(lines) {
        if more == Tokens::default() {
            break;
        }
        let row = row_of(&mut rows, &session);
        let said = dedupe(lines)
            .iter()
            .filter(|s| models_of(s) == models_of(&session))
            .fold(Tokens::default(), |sum, s| sum.plus(s.tokens()));
        let its = said.spent_since(row.tokens).at_most(more);
        row.tokens = row.tokens.plus(its);
        more = more.spent_since(its);
    }
    if more != Tokens::default() {
        if let Some(row) = heaviest(rows.iter_mut()) {
            row.tokens = row.tokens.plus(more);
        }
    }
    for session in newest(lines.iter().filter_map(|line| parse(line))) {
        add_session(&mut rows, &session);
    }
    if beside > 0 {
        match (heaviest(rows.iter_mut()), worker.first()) {
            (Some(row), _) => row.seconds += beside,
            (None, model) => {
                let (host, model) = model.cloned().unwrap_or_default();
                rows.push(ModelWork {
                    seconds: beside,
                    ..ModelWork::new(Ran::Own, &host, Some(&model))
                });
            }
        }
    }
    rows.retain(|row| {
        let is_stand_in = row.model.as_deref() == Some(STAND_IN_MODEL);
        !is_stand_in && (row.seconds > 0 || row.tokens != Tokens::default())
    });
    for row in &mut rows {
        row.agents = 1;
        let model = (row.host.clone(), row.model.clone().unwrap_or_default());
        row.connection = match &RanOn::of(vec![model], lines)[..] {
            [one] => one.connection.clone(),
            _ => None,
        };
    }
    rows
}

/// Counts the time of `session`, one of the run's own, in `rows`.
pub fn add_session(rows: &mut Vec<ModelWork>, session: &Spend) {
    let seconds = session.working_seconds.unwrap_or(0);
    if seconds > 0 {
        let row = row_of(rows, session);
        row.seconds += seconds;
        row.agents = 1;
    }
}

/// What the `helpers` did on each model, one still at work counted to `now`.
#[must_use]
pub fn of_helpers(helpers: &[Helper], now: i64) -> Vec<ModelWork> {
    let mut rows: Vec<ModelWork> = Vec::new();
    for helper in helpers {
        let ran = if helper.noticed == Noticed::Subagent {
            Ran::Subagent
        } else {
            Ran::Helper
        };
        let model = helper.model.as_deref();
        let known = |row: &ModelWork| row.ran == ran && row.is_on(&helper.host, model);
        let at = rows.iter().position(known).unwrap_or_else(|| {
            rows.push(ModelWork::new(ran, &helper.host, model));
            rows.len() - 1
        });
        let row = &mut rows[at];
        row.agents += helper.agents;
        match helper.worked(now) {
            Some(worked) => row.seconds += worked,
            None => row.untimed += helper.agents,
        }
        // The conversation of a subagent counts what it used.
        match (ran, helper.usage, helper.tokens) {
            (Ran::Subagent, ..) => {}
            (_, Some(usage), _) => row.tokens = row.tokens.plus(usage),
            (_, None, Some(told)) => row.unsplit += told,
            (_, None, None) => row.untold += helper.agents,
        }
    }
    rows
}

/// Adds what the `helpers` did to the rows of a run. A model that the run never worked on itself, only
/// its subagents, counts as theirs.
pub fn add_helpers(rows: &mut Vec<ModelWork>, helpers: &[Helper], now: i64) {
    let mut noticed = of_helpers(helpers, now);
    for theirs in noticed.iter_mut().filter(|row| row.ran == Ran::Subagent) {
        let is_theirs = |row: &ModelWork| {
            row.ran == Ran::Own
                && row.seconds == 0
                && row.is_on(&theirs.host, theirs.model.as_deref())
        };
        if let Some(at) = rows.iter().position(is_theirs) {
            theirs.tokens = theirs.tokens.plus(rows.remove(at).tokens);
        }
    }
    rows.append(&mut noticed);
}

#[cfg(test)]
mod tests {
    use super::{add_helpers, of_helpers, of_run, ModelWork, Ran};
    use crate::helpers::{Ended, Helper, Noticed};
    use crate::shift_records::Tokens;

    fn segment(id: &str, host: &str, model: &str, output: u64) -> String {
        format!("{id}\t{host}\t{model}\trollout\t0\toutput=0,reasoning=0\toutput={output},reasoning=0\t\n")
    }

    fn told(rows: &[ModelWork]) -> Vec<(&str, u64, u64)> {
        rows.iter()
            .map(|r| {
                (
                    r.model.as_deref().unwrap_or("?"),
                    r.seconds,
                    r.tokens.output,
                )
            })
            .collect()
    }

    #[test]
    fn each_model_of_a_run_has_its_own_time_and_tokens() {
        let segments = [segment("a", "claude", "opus", 90)
            + &segment("b", "claude", "haiku", 5)
            + &segment("c", "codex", "gpt", 7)];
        let lines = [
            "w 0 100 100 1 90 ticked host=claude/haiku+claude/opus",
            "w 100 160 60 1 7 ticked host=codex/gpt",
        ];
        let rows = of_run(&segments, &lines, 0, &[]);
        assert_eq!(
            told(&rows),
            [("opus", 100, 90), ("haiku", 0, 5), ("gpt", 60, 7)]
        );
    }

    #[test]
    fn a_model_only_the_sessions_name_is_told_with_what_they_say() {
        let segments = [segment("a", "claude", "opus", 90)];
        let lines = [
            "w 0 100 100 0 90 ticked host=claude/opus",
            "w 100 160 60 0 30 ticked host=codex/gpt",
        ];
        let rows = of_run(&segments, &lines, 0, &[]);
        assert_eq!(told(&rows), [("opus", 100, 90), ("gpt", 60, 30)]);
    }

    #[test]
    fn a_worker_that_wrote_no_session_has_its_time_on_the_model_it_was_started_with() {
        let worker = [("cursor".to_owned(), "grok".to_owned())];
        assert_eq!(told(&of_run(&[], &[], 40, &worker)), [("grok", 40, 0)]);
        assert_eq!(of_run(&[], &[], 0, &worker), []);
    }

    #[test]
    fn helpers_add_up_by_model_and_say_how_many_told_no_tokens() {
        let helper = |noticed, agents, tokens, usage| Helper {
            key: "k".into(),
            noticed,
            host: "cursor".into(),
            model: Some("grok".into()),
            name: None,
            task: None,
            item: None,
            from: 100,
            to: Some(160),
            ended: Some(Ended::Finished),
            agents,
            working: (agents > 1).then_some(900),
            tokens,
            usage,
            process: None,
        };
        let used = Tokens {
            output: 8,
            ..Tokens::default()
        };
        let rows = of_helpers(
            &[
                helper(Noticed::Command, 1, Some(5), None),
                helper(Noticed::Told, 20, None, Some(used)),
                helper(Noticed::Told, 3, None, None),
                helper(Noticed::Subagent, 1, Some(70), None),
            ],
            200,
        );
        let [helpers, subagents] = &rows[..] else {
            panic!("{rows:?}");
        };
        assert_eq!(
            (helpers.agents, helpers.seconds, helpers.tokens.output),
            (24, 60 + 900 + 900, 8)
        );
        assert_eq!((helpers.unsplit, helpers.untold), (5, 3));
        // Its conversation counts what a subagent used.
        assert_eq!(
            (subagents.ran, subagents.seconds, subagents.unsplit),
            (Ran::Subagent, 60, 0)
        );
    }

    #[test]
    fn a_model_only_subagents_ran_is_theirs_and_not_the_runs_own() {
        let segments = [segment("a", "claude", "opus", 90) + &segment("b", "claude", "haiku", 5)];
        let lines = ["w 0 100 100 1 95 ticked host=claude/haiku+claude/opus"];
        let mut rows = of_run(&segments, &lines, 0, &[]);
        let text = |model: &str| {
            format!(
                "noticed=subagent\nhost=claude\nmodel={model}\nfrom=10\nto=30\nended=finished\n"
            )
        };
        let helpers: Vec<Helper> = ["haiku", "opus"]
            .iter()
            .filter_map(|model| Helper::parse(model, &text(model)))
            .collect();
        add_helpers(&mut rows, &helpers, 100);
        let who: Vec<Ran> = rows.iter().map(|row| row.ran).collect();
        assert_eq!(who, [Ran::Own, Ran::Subagent, Ran::Subagent]);
        assert_eq!(
            told(&rows),
            [("opus", 100, 90), ("haiku", 20, 5), ("opus", 20, 0)]
        );
    }
}
