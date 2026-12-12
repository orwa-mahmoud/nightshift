//! Plan files: a punch list that waits its turn. Starting one from the shipped template, and
//! adding items under its `## Items`.

/// The shipped template with the workspace's paths written in: `$RUN` when a run is given, then
/// `$NIGHTSHIFT_WORKSPACE` and `$NS`.
#[must_use]
pub fn owner_template(text: &str, workspace: &str, run: Option<&str>) -> String {
    let ws = workspace.strip_suffix('/').unwrap_or(workspace);
    let ns = format!("{ws}/.nightshift");
    text.split_terminator('\n')
        .map(|line| {
            let line = run.map_or_else(|| line.to_owned(), |r| line.replace("$RUN", r));
            line.replace("$NIGHTSHIFT_WORKSPACE", ws)
                .replace("$NS", &ns)
        })
        .fold(String::new(), |out, line| out + &line + "\n")
}

/// A new plan from the filled template: its title, the shipped contract and gates (everything
/// after the template's title line and before `## Items`), then an empty `## Items`.
#[must_use]
pub fn new_from_template(name: &str, filled: &str) -> String {
    let mut out = format!("# Punch List — {name}\n");
    for line in filled.split_terminator('\n').skip(1) {
        let plain = line.strip_suffix('\r').unwrap_or(line);
        if plain
            .strip_prefix("## Items")
            .is_some_and(|rest| rest.chars().all(char::is_whitespace))
        {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("## Items\n\n");
    out
}

/// The plan with `add` placed at the end of its `## Items` section, before the next heading and
/// the blank lines that lead to it.
#[must_use]
pub fn insert_items(plan: &str, add: &str) -> String {
    let added_lines: Vec<&str> = add.split_terminator('\n').collect();
    let (mut out, mut blanks) = (String::new(), String::new());
    let (mut items, mut added) = (false, false);
    let put = |out: &mut String| {
        for l in &added_lines {
            out.push_str(l);
            out.push('\n');
        }
    };
    for raw in plan.split_terminator('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if !items {
            out.push_str(raw);
            out.push('\n');
            items = line
                .strip_prefix("## Items")
                .is_some_and(|rest| rest.chars().all(char::is_whitespace));
            continue;
        }
        if added {
            out.push_str(raw);
            out.push('\n');
            continue;
        }
        if line.starts_with("## ") {
            put(&mut out);
            added = true;
            out.push_str(&blanks);
            blanks.clear();
        } else if line.is_empty() {
            blanks.push_str(raw);
            blanks.push('\n');
            continue;
        } else {
            out.push_str(&blanks);
            blanks.clear();
        }
        out.push_str(raw);
        out.push('\n');
    }
    if !added {
        put(&mut out);
    }
    out.push_str(&blanks);
    out
}

/// Which items a split keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split<'a> {
    /// The contract and the ticked items.
    Closed,
    /// The contract and the open items.
    Open,
    /// The contract and the ticked and stopped items.
    Rest,
    /// The contract and every item but the one with this id.
    Without(&'a str),
    /// Only the item with this id.
    One(&'a str),
    /// Only the ticked items.
    Ticked,
}

/// Whether `line` carries the `<!-- id: <id> -->` comment.
#[must_use]
pub fn carries(line: &str, id: &str) -> bool {
    if id.is_empty() {
        return false;
    }
    let mut rest = line;
    while let Some(at) = rest.find("<!--") {
        let after = rest[at + 4..].trim_start();
        if let Some(v) = after.strip_prefix("id:") {
            let v = v.trim_start();
            if let Some(tail) = v.strip_prefix(id) {
                if tail.trim_start().starts_with("-->") {
                    return true;
                }
            }
        }
        rest = &rest[at + 4..];
    }
    false
}

/// A punch list split as Archive splits it: the contract above `## Items` and the sections after
/// them kept as they are (for the splits that keep the contract), and the items the split keeps,
/// each with its indented lines.
#[must_use]
pub fn split_items(text: &str, split: Split<'_>) -> String {
    let head = matches!(
        split,
        Split::Closed | Split::Open | Split::Rest | Split::Without(_)
    );
    let (mut out, mut blanks) = (String::new(), String::new());
    let (mut items, mut done, mut take, mut got) = (false, false, false, false);
    let push = |out: &mut String, raw: &str| {
        out.push_str(raw);
        out.push('\n');
    };
    for raw in text.split_terminator('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if !items {
            if head {
                push(&mut out, raw);
            }
            items = line
                .strip_prefix("## Items")
                .is_some_and(|r| r.chars().all(char::is_whitespace));
            continue;
        }
        if done {
            if head {
                push(&mut out, raw);
            }
            continue;
        }
        if line.starts_with("## ") {
            if head {
                out.push_str(&blanks);
                push(&mut out, raw);
            }
            blanks.clear();
            done = true;
            continue;
        }
        if line.is_empty() {
            blanks.push_str(raw);
            blanks.push('\n');
            continue;
        }
        let b = line.as_bytes();
        if b.len() >= 5
            && line.starts_with("- [")
            && b[4] == b']'
            && matches!(b[3], b' ' | b'x' | b'X' | b'-')
        {
            let mark = b[3];
            take = match split {
                Split::Open => mark == b' ',
                Split::Rest => mark != b' ',
                Split::One(id) => {
                    let t = !got && carries(line, id);
                    got |= t;
                    t
                }
                Split::Without(id) => !carries(line, id),
                Split::Closed | Split::Ticked => mark == b'x' || mark == b'X',
            };
            if take {
                if head {
                    out.push_str(&blanks);
                }
                push(&mut out, raw);
            }
            blanks.clear();
            continue;
        }
        if line.starts_with(|c: char| c.is_whitespace()) {
            if take {
                out.push_str(&blanks);
                push(&mut out, raw);
            }
            blanks.clear();
            continue;
        }
        take = false;
        if head {
            out.push_str(&blanks);
            push(&mut out, raw);
        }
        blanks.clear();
    }
    if head {
        out.push_str(&blanks);
    }
    out
}
