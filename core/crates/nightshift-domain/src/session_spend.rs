//! A session line's figures as the app reads them: when it ran, what it spent and on which model.
//! A receipt carries its lines in its `<!-- session-data` block; an item's session ledger is the
//! lines alone.

use crate::session_words::{EARLIER_SHIFT_FIELD, SHIFT_FIELD};
use crate::shift_records::{agent_name_parts, Tokens};

/// The positional fields a session line opens with.
const POSITIONAL: usize = 7;

/// What a line writes for a model its agent did not name.
pub const UNNAMED: &str = "-";

/// What Claude Code names in place of a model on a message it wrote itself, where no model ran.
const NO_MODEL: &str = "<synthetic>";

/// One session. `None` is a figure the line left out, which is not zero.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spend {
    pub shift: Option<String>,
    pub host: Option<String>,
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
        .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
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
        .filter(|p| p.rsplit('/').next() != Some(NO_MODEL))
        .collect();
    match (real.as_slice(), all.as_slice()) {
        ([], [only, ..]) => (only.split_once('/').map(|(host, _)| host.to_owned()), None),
        ([only], _) => match only.split_once('/') {
            Some((host, model)) if !host.is_empty() && !model.is_empty() => {
                (Some(host.to_owned()), Some(model.to_owned()))
            }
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
    Some(Spend {
        shift: extra(SHIFT_FIELD)
            .or_else(|| extra(EARLIER_SHIFT_FIELD))
            .map(str::to_owned),
        host,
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
    })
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
/// runtime kept. A line with no checkpoint is its own session.
#[must_use]
pub fn dedupe(lines: &[&str]) -> Vec<Spend> {
    let mut plain = Vec::new();
    let mut by_checkpoint: Vec<(String, Spend)> = Vec::new();
    for spend in lines.iter().filter_map(|l| parse(l)) {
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

/// What a shift spent beside its items, such as closing it after the last one: `all` that it and its
/// agents spent, less what its items' `sessions` say. It counts with the Coordinator's last session,
/// on the model at work then. `None` when nothing is left, or a session does not say what it spent.
#[must_use]
pub fn beside_items(all: Tokens, sessions: &[Spend]) -> Option<Spend> {
    let is_agents = |s: &&Spend| s.shift.as_deref().and_then(agent_name_parts).is_some();
    let last = sessions
        .iter()
        .filter(|s| !is_agents(s))
        .max_by_key(|s| s.started_at)?;
    let left = |all: u64, figure: fn(&Spend) -> Option<u64>| {
        let items = sessions.iter().map(figure).sum::<Option<u64>>()?;
        all.checked_sub(items).filter(|left| *left > 0)
    };
    let spend = Spend {
        host: last.host.clone(),
        model: last.model.clone(),
        started_at: last.started_at,
        input: left(all.input, |s| s.input),
        cache_write: left(all.cache_write, |s| s.cache_write),
        cache_read: left(all.cache_read, |s| s.cache_read),
        output: left(all.output, |s| s.output),
        reasoning: left(all.reasoning, |s| s.reasoning),
        ..Spend::default()
    };
    spend.output.is_some().then_some(spend)
}

#[cfg(test)]
mod tests {
    use super::{beside_items, dedupe, lines_from_receipt, parse};
    use crate::shift_records::Tokens;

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

    #[test]
    fn what_a_shift_spent_after_its_last_item_is_what_no_session_says() {
        let own = parse(LINE).unwrap();
        let builder = parse(
            &LINE
                .replace("run=tidy-logs", "run=tidy-logs-builder-ab12")
                .replace(" 1796148000 ", " 1796149000 ")
                .replace("claude-haiku", "claude-opus"),
        )
        .unwrap();
        let all = |output: u64| Tokens {
            input: 1010,
            cache_write: 100,
            cache_read: 2400,
            output,
            reasoning: 45,
        };
        let sessions = [own, builder];
        let left = beside_items(all(430), &sessions).unwrap();
        assert_eq!(
            (left.input, left.cache_write, left.cache_read, left.output),
            (Some(10), None, Some(400), Some(30))
        );
        assert_eq!(left.model.as_deref(), Some("claude-haiku"));
        assert_eq!(left.working_seconds, None);
        assert_eq!(beside_items(all(400), &sessions), None);
        assert_eq!(beside_items(all(430), &[]), None);
    }
}
