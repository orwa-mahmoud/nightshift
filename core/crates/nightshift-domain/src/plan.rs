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
