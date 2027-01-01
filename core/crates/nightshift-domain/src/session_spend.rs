//! A session line's figures as the app reads them: when it ran, what it spent and on which model.
//! A receipt carries its lines in its `<!-- session-data` block; an item's session ledger is the
//! lines alone.

use crate::model_names::shown;
use crate::session_words::{CONNECTION_FIELD, EARLIER_SHIFT_FIELD, SHIFT_FIELD};
use crate::shift_records::{agent_name_parts, spent_by_model, Model, Tokens};
use crate::usage_read::STAND_IN_MODEL;
use crate::usage_turns::same_turn;

/// The positional fields a session line opens with.
const POSITIONAL: usize = 7;

/// What a line writes for a model its agent did not name.
pub const UNNAMED: &str = "-";

/// One session. `None` is a figure the line left out, which is not zero.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spend {
    pub shift: Option<String>,
    pub host: Option<String>,
    /// The connection of the host it ran on; `None` when the line names none.
    pub connection: Option<String>,
    pub model: Option<String>,
    pub checkpoint: Option<String>,
    pub started_at: Option<u64>,
    pub ended_at: Option<u64>,
    pub working_seconds: Option<u64>,
    pub paused_seconds: Option<u64>,
    pub pause_reason: Option<String>,
    pub input: Option<u64>,
    pub cache_write: Option<u64>,
    pub cache_read: Option<u64>,
    pub output: Option<u64>,
    pub reasoning: Option<u64>,
    /// How the session ended: `ticked`, `stopped` and the rest, as the line wrote it.
    pub outcome: String,
    /// The turns whose figures the host reported whole, each by its identity. A turn that covers
    /// several items stands on the line of each.
    pub turns: Vec<(String, Tokens)>,
}

/// A host, the connection of it and the model an agent ran on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RanOn {
    pub host: String,
    /// `None` where no session names one, which is the host's default one.
    pub connection: Option<String>,
    pub model: String,
}

impl RanOn {
    /// Each of `models` on every connection the session `lines` name for it; one whose model no
    /// session names is on those of its host.
    #[must_use]
    pub fn of(models: Vec<Model>, lines: &[&str]) -> Vec<Self> {
        let sessions: Vec<Spend> = lines.iter().filter_map(|l| parse(l)).collect();
        let on = |host: &str, model: Option<&str>| {
            let mut found: Vec<Option<String>> = Vec::new();
            for s in sessions.iter().filter(|s| s.ran(host, model)) {
                if !found.contains(&s.connection) {
                    found.push(s.connection.clone());
                }
            }
            found
        };
        let mut out = Vec::new();
        for (host, model) in models {
            let named = on(&host, Some(&model));
            let mut connections = if named.is_empty() {
                on(&host, None)
            } else {
                named
            };
            if connections.is_empty() {
                connections.push(None);
            }
            out.extend(connections.into_iter().map(|connection| Self {
                host: host.clone(),
                connection,
                model: model.clone(),
            }));
        }
        out
    }
}

impl Spend {
    /// Whether it is of the shift or the agent called `name`; one that names none is.
    #[must_use]
    pub fn is_of(&self, name: &str) -> bool {
        self.shift.as_deref().is_none_or(|shift| shift == name)
    }

    /// The agent and model it names. One that changed model part way names each; the last is the one
    /// it ended on.
    #[must_use]
    pub fn agent(&self) -> Option<Model> {
        if let (Some(host), Some(model)) = (&self.host, &self.model) {
            return Some((host.clone(), model.clone()));
        }
        let last = self.model.as_deref()?.rsplit('+').next()?;
        let (host, model) = last.split_once('/').unwrap_or((last, ""));
        (!host.is_empty()).then(|| (host.to_owned(), model.to_owned()))
    }

    /// The models that worked in it, each once: of two spellings of one model the later stands, a
    /// family alone gives way to its version, and a host that names a model beside one it does not
    /// name has the named one.
    #[must_use]
    pub fn worked(&self) -> Vec<Model> {
        let named: Vec<Model> = match (&self.host, &self.model) {
            (Some(host), model) => vec![(host.clone(), model.clone().unwrap_or_default())],
            (None, model) => model
                .as_deref()
                .unwrap_or_default()
                .split('+')
                .map(|one| one.split_once('/').unwrap_or((one, "")))
                .filter(|(host, _)| !host.is_empty())
                .map(|(host, model)| (host.to_owned(), model.to_owned()))
                .collect(),
        };
        let is_unnamed = |model: &str| model.is_empty() || model == UNNAMED;
        let gives_way = |at: usize, (host, model): &Model| {
            let name = shown(model);
            named.iter().enumerate().any(|(other, (on, by))| {
                if other == at || on != host || is_unnamed(by) {
                    return false;
                }
                let by = shown(by);
                let is_later_spelling = by == name && other > at;
                is_unnamed(model) || is_later_spelling || by.starts_with(&format!("{name} "))
            })
        };
        named
            .iter()
            .enumerate()
            .filter(|(at, one)| !gives_way(*at, one))
            .map(|(_, one)| one.clone())
            .collect()
    }

    /// Whether it was on `host`, and on `model` when one is named.
    fn ran(&self, host: &str, model: Option<&str>) -> bool {
        self.agent().is_some_and(|(own, _)| own == host)
            && model.is_none_or(|model| {
                let all = self.model.as_deref().unwrap_or_default();
                all.split('+')
                    .any(|m| m == model || m.split_once('/') == Some((host, model)))
            })
    }

    /// Its figures, one it did not report as none.
    pub(crate) fn tokens(&self) -> Tokens {
        Tokens {
            input: self.input.unwrap_or(0),
            cache_write: self.cache_write.unwrap_or(0),
            cache_read: self.cache_read.unwrap_or(0),
            output: self.output.unwrap_or(0),
            reasoning: self.reasoning.unwrap_or(0),
        }
    }

    /// The session with `more` counted in its figures.
    fn add(&mut self, more: Tokens) {
        let sum = self.tokens().plus(more);
        self.input = Some(sum.input);
        self.cache_write = Some(sum.cache_write);
        self.cache_read = Some(sum.cache_read);
        self.output = Some(sum.output);
        self.reasoning = Some(sum.reasoning);
    }

    /// Whether it is of the shift called `name` itself, not of one of its agents. A shift's own name
    /// may end as an agent's does.
    fn is_own(&self, name: &str) -> bool {
        self.shift
            .as_deref()
            .is_none_or(|shift| shift == name || agent_name_parts(shift).is_none())
    }
}

/// The turn a line's `turn=` names: `identity/figures/items`.
fn turn(value: &str) -> Option<(String, Tokens)> {
    let mut parts = value.splitn(3, '/');
    let (id, fields) = (crate::usage_turns::dec(parts.next()?), parts.next()?);
    let host = id.split(':').next().unwrap_or("").to_owned();
    (!id.is_empty()).then(|| (id, Tokens::recorded(&host, fields)))
}

/// The runtime's own encoding for a value that rides in one field.
fn decode(value: &str) -> String {
    value
        .replace("%20", " ")
        .replace("%09", "\t")
        .replace("%25", "%")
}

/// A count the line reports; `-` and `off` are not reported.
fn count(value: Option<&str>) -> Option<u64> {
    value
        .filter(|v| crate::words::is_digits(v))
        .and_then(|v| v.parse().ok())
}

/// A session that names one host and model is that model's; one that names several keeps the
/// whole host field as its model, so its tokens stay one figure. A message no model wrote names
/// none, and is left out beside one that does.
fn host_and_model(value: Option<&str>) -> (Option<String>, Option<String>) {
    let Some(value) = value.filter(|v| !v.is_empty()) else {
        return (None, None);
    };
    let all: Vec<&str> = value.split('+').filter(|p| !p.is_empty()).collect();
    let real: Vec<&str> = all
        .iter()
        .copied()
        .filter(|p| p.rsplit('/').next() != Some(STAND_IN_MODEL))
        .collect();
    match (real.as_slice(), all.as_slice()) {
        ([], [only, ..]) => (only.split_once('/').map(|(host, _)| host.to_owned()), None),
        ([only], _) => match only.split_once('/') {
            Some((host, model)) if !host.is_empty() && !model.is_empty() => {
                (Some(host.to_owned()), Some(model.to_owned()))
            }
            Some((host, "")) if !host.is_empty() => (Some(host.to_owned()), None),
            _ => (None, Some((*only).to_owned())),
        },
        _ => (None, Some(real.join("+"))),
    }
}

/// One session line; `None` for a line that is not one.
#[must_use]
pub fn parse(line: &str) -> Option<Spend> {
    let fields: Vec<&str> = line.split([' ', '\t']).filter(|f| !f.is_empty()).collect();
    if fields.len() < POSITIONAL || fields[6].is_empty() {
        return None;
    }
    let extras: Vec<(&str, String)> = fields[POSITIONAL..]
        .iter()
        .filter_map(|f| {
            let (k, v) = f.split_once('=')?;
            (!k.is_empty()).then(|| (k, decode(v)))
        })
        .collect();
    let extra = |name: &str| {
        extras
            .iter()
            .rev()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.as_str())
    };
    let (host, model) = host_and_model(extra("host"));
    let turns = fields[POSITIONAL..]
        .iter()
        .filter_map(|f| turn(f.strip_prefix("turn=")?))
        .collect();
    let mut spend = Spend {
        shift: extra(SHIFT_FIELD)
            .or_else(|| extra(EARLIER_SHIFT_FIELD))
            .map(str::to_owned),
        host,
        connection: extra(CONNECTION_FIELD).map(str::to_owned),
        model,
        checkpoint: extra("checkpoint").map(str::to_owned),
        started_at: count(Some(fields[1])),
        ended_at: count(Some(fields[2])),
        working_seconds: count(Some(fields[3])),
        paused_seconds: count(extra("paused")),
        pause_reason: extra("why").map(str::to_owned),
        input: count(Some(fields[4])),
        cache_write: count(extra("cw")),
        cache_read: count(extra("cr")),
        output: count(Some(fields[5])),
        reasoning: count(extra("rea")),
        outcome: fields[6].to_owned(),
        turns,
    };
    if let (Some(host), Some(input)) = (&spend.host, spend.input) {
        let figure = |name: &str, n: Option<u64>| n.map_or_default(|n| format!(",{name}={n}"));
        let recorded = format!(
            "input={input}{}{}{}",
            figure("cache_write", spend.cache_write),
            figure("cache_read", spend.cache_read),
            figure("reasoning", spend.reasoning)
        );
        spend.input = Some(Tokens::recorded(host, &recorded).input);
    }
    Some(spend)
}

/// The lines a receipt's session block carries; text outside the block is not a measurement.
#[must_use]
pub fn lines_from_receipt(text: &str) -> Vec<&str> {
    let mut lines = text.lines();
    if !lines.any(|l| l.contains("<!-- session-data")) {
        return Vec::new();
    }
    lines
        .take_while(|l| !l.contains("-->"))
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect()
}

/// The lines of an item's session ledger.
#[must_use]
pub fn lines_from_ledger(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect()
}

/// The sessions of `lines`, a checkpoint written twice once: the later line is the one the
/// runtime kept. A line with no checkpoint is its own session. A turn several lines name counts
/// with the first of them.
#[must_use]
pub fn dedupe(lines: &[&str]) -> Vec<Spend> {
    let mut plain = newest(lines.iter().filter_map(|l| parse(l)));
    let mut counted: Vec<String> = Vec::new();
    for spend in &mut plain {
        for (id, spent) in spend.turns.clone() {
            if !counted.iter().any(|known| same_turn(known, &id)) {
                counted.push(id);
                spend.add(spent);
            }
        }
    }
    plain
}

/// The `sessions`, the later of two with one checkpoint, and first those that have none.
pub(crate) fn newest(sessions: impl Iterator<Item = Spend>) -> Vec<Spend> {
    let mut plain = Vec::new();
    let mut by_checkpoint: Vec<(String, Spend)> = Vec::new();
    for spend in sessions {
        match spend.checkpoint.clone() {
            None => plain.push(spend),
            Some(c) => match by_checkpoint.iter_mut().find(|(k, _)| *k == c) {
                Some(slot) => slot.1 = spend,
                None => by_checkpoint.push((c, spend)),
            },
        }
    }
    plain.extend(by_checkpoint.into_iter().map(|(_, s)| s));
    plain
}

/// What the shift called `name` spent beside its items, such as closing it after the last one: `all`
/// that it and its agents spent, by host and model, less what its items' `sessions` say and less
/// `elsewhere`, what it spent on items another shift's receipts hold now. Each model has what is left
/// of its own; what no model has left counts with the Coordinator's last session. Nothing when
/// nothing is left.
#[must_use]
pub fn beside_items(
    name: &str,
    all: &[(Model, Tokens)],
    sessions: &[Spend],
    elsewhere: Tokens,
) -> Vec<Spend> {
    let Some(last) = sessions
        .iter()
        .filter(|s| s.is_own(name))
        .max_by_key(|s| s.started_at)
    else {
        return Vec::new();
    };
    let sum = |spent: &mut dyn Iterator<Item = Tokens>| spent.fold(Tokens::default(), Tokens::plus);
    let mut left = sum(&mut all.iter().map(|(_, spent)| *spent))
        .spent_since(sum(&mut sessions.iter().map(Spend::tokens)).plus(elsewhere));
    if left == Tokens::default() {
        return Vec::new();
    }
    let entry = |host: Option<String>, model: Option<String>, at: Option<u64>, spent: Tokens| {
        let figure = |n: u64| (n > 0).then_some(n);
        Spend {
            host,
            model,
            started_at: at,
            input: figure(spent.input),
            cache_write: figure(spent.cache_write),
            cache_read: figure(spent.cache_read),
            output: figure(spent.output),
            reasoning: figure(spent.reasoning),
            ..Spend::default()
        }
    };
    let mut out = Vec::new();
    for ((host, model), spent) in all.iter().filter(|((_, model), _)| !model.is_empty()) {
        let own = |s: &&Spend| {
            s.host.as_deref() == Some(host.as_str()) && s.model.as_deref() == Some(model.as_str())
        };
        let said = sum(&mut sessions.iter().filter(own).map(Spend::tokens));
        let its = spent.spent_since(said).at_most(left);
        if its == Tokens::default() {
            continue;
        }
        left = left.spent_since(its);
        let at = sessions
            .iter()
            .filter(own)
            .filter_map(|s| s.started_at)
            .max();
        out.push(entry(
            Some(host.clone()),
            Some(model.clone()),
            at.or(last.started_at),
            its,
        ));
    }
    if left != Tokens::default() {
        out.push(entry(
            last.host.clone(),
            last.model.clone(),
            last.started_at,
            left,
        ));
    }
    out
}

/// What a shift or an agent spent, by host and model: what its usage `segments` files add up to, and
/// each turn its session `lines` name that no segment holds.
#[must_use]
pub fn by_model(segments: &[String], lines: &[&str]) -> Vec<(Model, Tokens)> {
    let mut all: Vec<(Model, Tokens)> = Vec::new();
    let mut add = |model: Model, spent: Tokens| match all.iter_mut().find(|(m, _)| *m == model) {
        Some((_, sum)) => *sum = sum.plus(spent),
        None => all.push((model, spent)),
    };
    let mut held: Vec<String> = Vec::new();
    for text in segments {
        held.extend(
            text.lines()
                .filter_map(|l| l.split('\t').next())
                .map(str::to_owned),
        );
        for (model, spent) in spent_by_model(Some(text)) {
            add(model, spent);
        }
    }
    for session in newest(lines.iter().filter_map(|l| parse(l))) {
        let model = (
            session.host.unwrap_or_default(),
            session.model.unwrap_or_default(),
        );
        for (id, spent) in session.turns {
            if !held.iter().any(|known| same_turn(known, &id)) {
                held.push(id);
                add(model.clone(), spent);
            }
        }
    }
    all
}

/// All that a shift or an agent spent, as [`by_model`] counts it, with what its session `lines` say
/// beyond that: an item it took over brings its earlier sessions, which its own segments never held.
#[must_use]
pub fn whole(segments: &[String], lines: &[&str]) -> Tokens {
    let sum = |spent: &mut dyn Iterator<Item = Tokens>| spent.fold(Tokens::default(), Tokens::plus);
    let counted = sum(&mut by_model(segments, lines).iter().map(|(_, spent)| *spent));
    let said = sum(&mut dedupe(lines).iter().map(Spend::tokens));
    counted.plus(said.spent_since(counted))
}

/// What the `sessions` that the shift called `name` or its agents worked spent together.
#[must_use]
pub fn spent_by(name: &str, sessions: &[Spend]) -> Tokens {
    sessions
        .iter()
        .filter(|s| {
            s.shift.as_deref().is_some_and(|shift| {
                shift == name || agent_name_parts(shift).is_some_and(|(of, _, _)| of == name)
            })
        })
        .fold(Tokens::default(), |sum, s| sum.plus(s.tokens()))
}

#[cfg(test)]
mod tests {
    use super::{beside_items, by_model, dedupe, lines_from_receipt, parse, whole};
    use crate::shift_records::{Model, Tokens};

    const LINE: &str = "b22d 1796148000 1796149800 1800 500 200 ticked cw=50 cr=1000 rea=20 paused=0 host=claude/claude-haiku run=tidy-logs checkpoint=b22d:2";

    #[test]
    fn a_line_names_its_figures_and_its_model() {
        let s = parse(LINE).unwrap();
        assert_eq!(
            (s.started_at, s.working_seconds, s.input, s.cache_read),
            (Some(1_796_148_000), Some(1800), Some(500), Some(1000))
        );
        assert_eq!(
            (s.host.as_deref(), s.model.as_deref(), s.shift.as_deref()),
            (Some("claude"), Some("claude-haiku"), Some("tidy-logs"))
        );
        assert_eq!(parse("a b c"), None);
        assert_eq!(
            parse("x - - - off off open host=a/b+c/d")
                .unwrap()
                .model
                .as_deref(),
            Some("a/b+c/d")
        );
        let unnamed = parse("x - - - off off open host=codex/").unwrap();
        assert_eq!(
            (unnamed.host.as_deref(), unnamed.model),
            (Some("codex"), None)
        );
    }

    #[test]
    fn a_receipt_gives_its_block_and_a_checkpoint_counts_once() {
        let text = format!(
            "x\n<!-- session-data\n{LINE}\n{}\n-->\n{LINE}\n",
            LINE.replace(" 500 ", " 600 ")
        );
        let lines = lines_from_receipt(&text);
        assert_eq!(lines.len(), 2);
        let sessions = dedupe(&lines);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].input, Some(600));
    }

    /// The host and model of a segment, with the tokens it read fresh and wrote.
    fn spent(host: &str, model: &str, input: u64, output: u64) -> (Model, Tokens) {
        let tokens = Tokens {
            input,
            output,
            ..Tokens::default()
        };
        ((host.to_owned(), model.to_owned()), tokens)
    }

    #[test]
    fn what_a_shift_spent_after_its_last_item_goes_to_the_model_that_spent_it() {
        let own = parse(LINE).unwrap();
        let builder = parse(
            &LINE
                .replace("run=tidy-logs", "run=tidy-logs-builder-ab12")
                .replace(" 1796148000 ", " 1796149000 ")
                .replace("claude/claude-haiku", "cursor/grok"),
        )
        .unwrap();
        let sessions = [own, builder];
        let of = |all: &[(Model, Tokens)], elsewhere| {
            beside_items("tidy-logs", all, &sessions, elsewhere)
                .into_iter()
                .map(|s| (s.model.unwrap(), s.input, s.output))
                .collect::<Vec<_>>()
        };
        let all = [
            spent("claude", "claude-haiku", 510, 230),
            spent("cursor", "grok", 500, 270),
        ];
        let none = Tokens::default();
        assert_eq!(
            of(&all, none),
            [
                ("claude-haiku".to_owned(), Some(10), Some(30)),
                ("grok".to_owned(), None, Some(70))
            ]
        );
        let elsewhere = Tokens {
            input: 10,
            output: 100,
            ..none
        };
        assert_eq!(of(&all, elsewhere), []);
        let mut cached = spent("claude", "claude-haiku", 1_000, 400);
        cached.1.cache_read = 5_000;
        let beside = beside_items("tidy-logs", &[cached], &sessions, none);
        assert_eq!(
            beside
                .iter()
                .map(|s| (s.output, s.cache_read))
                .collect::<Vec<_>>(),
            [(None, Some(3_000))]
        );
        assert_eq!(beside_items("tidy-logs", &all, &[], none), []);
    }

    #[test]
    fn a_shift_named_as_an_agent_is_still_has_its_own_spend() {
        let line = LINE.replace("run=tidy-logs", "run=notes-and-the-review-page");
        let sessions = [parse(&line).unwrap()];
        let all = [spent("claude", "claude-haiku", 500, 260)];
        let left = beside_items(
            "notes-and-the-review-page",
            &all,
            &sessions,
            Tokens::default(),
        );
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].output, Some(60));
    }

    #[test]
    fn a_turn_counts_once_though_it_covers_two_items() {
        let line = |mark: u8, turn: &str| {
            format!("a 10 20 10 - - ticked cw=- cr=- rea=- host=cursor/grok checkpoint=a:{mark} turn=cursor:s1:{turn}/input=7,cache_write=0,cache_read=900,output=30,reasoning=4/x")
        };
        let lines = [line(1, "t1"), line(2, "t1"), line(3, "t2")];
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let output: Vec<_> = dedupe(&refs).iter().map(|s| (s.input, s.output)).collect();
        assert_eq!(
            output,
            [(Some(7), Some(30)), (None, None), (Some(7), Some(30))]
        );
    }

    #[test]
    fn a_shift_spent_its_segments_and_the_turns_none_of_them_holds() {
        let turn = |id: &str, output: u64| {
            format!("a 10 20 10 - - ticked cw=- cr=- rea=- host=cursor/grok turn=cursor:{id}/input=7,cache_write=0,cache_read=900,output={output},reasoning=4/x")
        };
        let (held, missed) = (turn("s1:t1", 30), turn("s1:t2", 5));
        let lines = [LINE, &held, &missed, &missed];
        let segments = "claude.jsonl\tclaude\topus\trollout\t0\toutput=0\toutput=250\ncursor:s1:t1\tcursor\tgrok\tstop-payload\t0\toutput=0\toutput=30\n";
        assert_eq!(whole(&[segments.to_owned()], &lines).output, 285);
        assert_eq!(whole(&[], &lines).output, 235);
        let grok = by_model(&[segments.to_owned()], &lines)
            .into_iter()
            .find(|((_, model), _)| model == "grok");
        assert_eq!(grok.map(|(_, spent)| spent.output), Some(35));
    }

    #[test]
    fn cached_text_that_cursors_editor_counts_as_input_is_taken_out() {
        let input = |figures: &str| parse(&format!("a 10 20 10 {figures}")).unwrap().input;
        assert_eq!(
            input("1000 5 ticked cw=50 cr=900 rea=- host=cursor/grok"),
            Some(50)
        );
        assert_eq!(
            input("1000 5 ticked cw=50 cr=900 rea=2 host=cursor/grok"),
            Some(1000)
        );
        assert_eq!(
            input("1000 5 ticked cw=50 cr=900 rea=- host=claude/opus"),
            Some(1000)
        );
    }
}
