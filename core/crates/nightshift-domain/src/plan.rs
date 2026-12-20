//! Plan files: a punch list that waits its turn. Starting one from the shipped template, and
//! adding items under its `## Items`.

/// The shipped template with the workspace's paths written in: the shift's folder for `$SHIFT`, when
/// `shift` gives it, then `$NIGHTSHIFT_WORKSPACE` and `$NS`. A plan made earlier says `$RUN` for that
/// folder.
#[must_use]
pub fn owner_template(text: &str, workspace: &str, shift: Option<&str>) -> String {
    let ws = workspace.strip_suffix('/').unwrap_or(workspace);
    let ns = format!("{ws}/.nightshift");
    text.split_terminator('\n')
        .map(|line| {
            let line = shift.map_or_else(
                || line.to_owned(),
                |folder| line.replace("$SHIFT", folder).replace("$RUN", folder),
            );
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
    let mut splitter = Splitter {
        split,
        head: matches!(
            split,
            Split::Closed | Split::Open | Split::Rest | Split::Without(_)
        ),
        out: String::new(),
        blanks: String::new(),
        part: Part::Contract,
        take: false,
        got: false,
    };
    for raw in text.split_terminator('\n') {
        splitter.line(raw);
    }
    if splitter.head {
        splitter.out.push_str(&splitter.blanks);
    }
    splitter.out
}

/// Which part of a punch list a line is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The contract, above `## Items`.
    Contract,
    Items,
    /// The sections after the items.
    After,
}

/// A punch list being split line by line, and where the split stands.
struct Splitter<'a> {
    split: Split<'a>,
    /// The split keeps the contract and the sections after the items.
    head: bool,
    out: String,
    /// Blank lines held until the next kept line.
    blanks: String,
    part: Part,
    /// The current item is kept, and with it its indented lines.
    take: bool,
    /// The one item a `One` split keeps was found.
    got: bool,
}

impl Splitter<'_> {
    fn push(&mut self, raw: &str) {
        self.out.push_str(raw);
        self.out.push('\n');
    }

    /// Writes the held blank lines, then `raw`.
    fn push_after_blanks(&mut self, raw: &str) {
        self.out.push_str(&self.blanks);
        self.push(raw);
    }

    fn line(&mut self, raw: &str) {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if self.outside_items(raw, line) {
            return;
        }
        if line.starts_with("## ") {
            if self.head {
                self.push_after_blanks(raw);
            }
            self.blanks.clear();
            self.part = Part::After;
            return;
        }
        if line.is_empty() {
            self.blanks.push_str(raw);
            self.blanks.push('\n');
            return;
        }
        if let Some(mark) = item_mark(line) {
            self.item(raw, line, mark);
        } else if line.starts_with(|c: char| c.is_whitespace()) {
            if self.take {
                self.push_after_blanks(raw);
            }
        } else {
            self.take = false;
            if self.head {
                self.push_after_blanks(raw);
            }
        }
        self.blanks.clear();
    }

    /// Whether `line` lies above the items or in the sections after them, which only the
    /// splits that keep the contract keep.
    fn outside_items(&mut self, raw: &str, line: &str) -> bool {
        if self.part == Part::Items {
            return false;
        }
        if self.head {
            self.push(raw);
        }
        if self.part == Part::Contract
            && line
                .strip_prefix("## Items")
                .is_some_and(|r| r.chars().all(char::is_whitespace))
        {
            self.part = Part::Items;
        }
        true
    }

    /// An item line with its checkbox `mark`, kept when the split keeps the item.
    fn item(&mut self, raw: &str, line: &str, mark: u8) {
        self.take = self.keeps(line, mark);
        if !self.take {
            return;
        }
        if self.head {
            self.out.push_str(&self.blanks);
        }
        self.push(raw);
    }

    fn keeps(&mut self, line: &str, mark: u8) -> bool {
        match self.split {
            Split::Open => mark == b' ',
            Split::Rest => mark != b' ',
            Split::One(id) => {
                let t = !self.got && carries(line, id);
                self.got |= t;
                t
            }
            Split::Without(id) => !carries(line, id),
            Split::Closed | Split::Ticked => mark == b'x' || mark == b'X',
        }
    }
}

/// The checkbox mark of an item line (`- [ ]`, `- [x]`, `- [-]`), or `None` for any other line.
fn item_mark(line: &str) -> Option<u8> {
    let b = line.as_bytes();
    (b.len() >= 5
        && line.starts_with("- [")
        && b[4] == b']'
        && matches!(b[3], b' ' | b'x' | b'X' | b'-'))
    .then(|| b[3])
}
