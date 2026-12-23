//! A council's entries as its record keeps them: each written to JSON and read back.

use serde_json::{json, Value};

use nightshift_domain::council::{Action, Context, Entry};

pub(super) fn context_key(c: Context) -> &'static str {
    match c {
        Context::Changes => "changes",
        Context::Transcript => "transcript",
    }
}

pub(super) fn entry_json(e: &Entry, at: &str) -> Value {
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
        Entry::Unanswered { participant, why } => {
            json!({ "kind": "unanswered", "participant": participant, "why": why })
        }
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
        Entry::Stopped { by } => json!({ "kind": "stopped", "by": by }),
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

pub(super) fn entry_of(v: &Value) -> Option<(Entry, String)> {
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
        "unanswered" => Entry::Unanswered {
            participant: s("participant")?,
            why: s("why"),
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
        "stopped" => Entry::Stopped { by: s("by")? },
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
