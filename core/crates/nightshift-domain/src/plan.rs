//! Plan files: a punch list that waits its turn. Starting one from the shipped template, and
//! adding items under its `## Items`.

/// The shipped template with the workspace's paths written in: the shift's folder for `$SHIFT`, when
/// `shift` gives it, then `$NIGHTSHIFT_WORKSPACE`, and `records`, the records folder, for `$NS`. A
/// plan made earlier says `$RUN` for the shift's folder.
#[must_use]
pub fn owner_template(text: &str, workspace: &str, records: &str, shift: Option<&str>) -> String {
    let ws = workspace.strip_suffix('/').unwrap_or(workspace);
    text.split_terminator('\n')
        .map(|line| {
            let line = shift.map_or_else(
                || line.to_owned(),
                |folder| line.replace("$SHIFT", folder).replace("$RUN", folder),
            );
            line.replace("$NIGHTSHIFT_WORKSPACE", ws)
                .replace("$NS", records)
        })
        .fold(String::new(), |out, line| out + &line + "\n")
}

/// The heading of a catalog entry's section that says when to use it: what the entry is for, not
/// part of what it gives.
const WHEN_TO_USE: &str = "When to use";

/// What a plan-contracts catalog entry gives a plan: its sections, without the entry's title and
/// its `## When to use` section.
#[must_use]
pub fn contract_text(entry: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for (at, raw) in entry.split_terminator('\n').enumerate() {
        let line = crate::line_ends::bare(raw);
        if at == 0 && line.starts_with("# ") {
            continue;
        }
        if let Some(heading) = line.strip_prefix("## ") {
            skipping = heading.trim().eq_ignore_ascii_case(WHEN_TO_USE);
        }
        if !skipping {
            out.push_str(line);
            out.push('\n');
        }
    }
    let body = out.trim_matches('\n');
    if body.is_empty() {
        String::new()
    } else {
        format!("{body}\n")
    }
}

/// `template` with `contract` written above its `## Gates` heading, or above `## Items` when it
/// has no gates, or at its end when it has neither.
#[must_use]
pub fn with_contract(template: &str, contract: &str) -> String {
    let contract = contract.trim_matches('\n');
    if contract.is_empty() {
        return template.to_owned();
    }
    let lines: Vec<&str> = template.split_terminator('\n').collect();
    let heading = |name: &str| {
        lines.iter().position(|raw| {
            raw.strip_suffix('\r')
                .unwrap_or(raw)
                .strip_prefix(name)
                .is_some_and(|rest| rest.chars().all(char::is_whitespace))
        })
    };
    let at = heading("## Gates")
        .or_else(|| heading("## Items"))
        .unwrap_or(lines.len());
    let before = lines[..at].join("\n");
    let before = before.trim_end_matches('\n');
    let after = lines[at..].join("\n");
    let mut out = String::new();
    if !before.is_empty() {
        out.push_str(before);
        out.push_str("\n\n");
    }
    out.push_str(contract);
    out.push('\n');
    if !after.is_empty() {
        out.push('\n');
        out.push_str(&after);
        out.push('\n');
    }
    out
}

/// A new plan from the filled template: its title, the contract and gates (everything after the
/// template's title line and before `## Items`), then an empty `## Items`.
#[must_use]
pub fn new_from_template(name: &str, filled: &str) -> String {
    let mut out = format!("# Punch List — {name}\n");
    for line in filled.split_terminator('\n').skip(1) {
        let plain = crate::line_ends::bare(line);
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
        let line = crate::line_ends::bare(raw);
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

/// A punch list split as Archive splits it: the contract above `## Items` kept as it is and, below
/// it, every line that is of no item (for the splits that keep the contract), and the items the
/// split keeps, each with its indented lines. An item under a later heading is an item too.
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
        below: false,
        item: None,
        got: false,
        held: Held::default(),
    };
    for raw in text.split_terminator('\n') {
        splitter.line(raw);
    }
    splitter.flush_held();
    if splitter.head {
        splitter.out.push_str(&splitter.blanks);
    }
    splitter.out
}

/// A punch list being split line by line, and where the split stands.
struct Splitter<'a> {
    split: Split<'a>,
    /// The split keeps the contract and the lines that are of no item.
    head: bool,
    out: String,
    /// Blank lines held until the next kept line.
    blanks: String,
    /// The line is below `## Items`.
    below: bool,
    /// Whether the item being read is kept, and with it its indented lines; `None` outside one.
    item: Option<bool>,
    /// The one item a `One` split keeps was found.
    got: bool,
    /// The item `Open` and `Rest` are still reading, kept or dropped once its closing is known.
    held: Held,
}

/// An item whose lines wait until its closing is known.
#[derive(Default)]
struct Held {
    text: String,
    mark: Option<u8>,
    closed: bool,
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
        let line = crate::line_ends::bare(raw);
        if !self.below {
            self.contract(raw, line);
            return;
        }
        if matches!(self.split, Split::Open | Split::Rest) {
            self.held_line(raw, line);
            return;
        }
        if line.is_empty() {
            self.blanks.push_str(raw);
            self.blanks.push('\n');
            return;
        }
        if let Some(mark) = item_mark(line) {
            self.item(raw, line, mark);
        } else {
            if !line.starts_with(|c: char| c.is_whitespace()) {
                self.item = None;
            }
            if self.item.unwrap_or(self.head) {
                self.push_after_blanks(raw);
            }
        }
        self.blanks.clear();
    }

    /// `Open` and `Rest` wait until the item's lines are read: a closed item is not open work.
    fn held_line(&mut self, raw: &str, line: &str) {
        if line.is_empty() {
            self.blanks.push_str(raw);
            self.blanks.push('\n');
            return;
        }
        if let Some(mark) = item_mark(line) {
            let lead = self.flush_held();
            if self.blanks.is_empty() {
                self.blanks = lead;
            }
            self.held.mark = Some(mark);
            self.held.closed = false;
            if self.head {
                self.held.text.push_str(&self.blanks);
            }
            self.held.text.push_str(raw);
            self.held.text.push('\n');
            self.blanks.clear();
            return;
        }
        if !line.starts_with(|c: char| c.is_whitespace()) {
            self.flush_held();
            if self.head {
                self.push_after_blanks(raw);
            }
            self.blanks.clear();
            return;
        }
        if self.held.mark.is_some() {
            self.held.text.push_str(&self.blanks);
            self.held.text.push_str(raw);
            self.held.text.push('\n');
            if crate::item_closing::in_body(&[line]).is_some() {
                self.held.closed = true;
            }
        } else if self.head {
            self.push_after_blanks(raw);
        }
        self.blanks.clear();
    }

    /// Keeps or drops the item in hand, and gives back the blank lines above one that was dropped, for
    /// the item that takes its place.
    fn flush_held(&mut self) -> String {
        let Some(mark) = self.held.mark.take() else {
            return String::new();
        };
        let open_work = mark == b' ' && !self.held.closed;
        let kept = match self.split {
            Split::Open => open_work,
            Split::Rest => !open_work,
            _ => false,
        };
        if kept {
            self.out.push_str(&self.held.text);
        }
        self.held.closed = false;
        let held = std::mem::take(&mut self.held.text);
        if kept {
            return String::new();
        }
        held.chars().take_while(|c| *c == '\n').collect()
    }

    /// A line above the items, which only the splits that keep the contract keep.
    fn contract(&mut self, raw: &str, line: &str) {
        if self.head {
            self.push(raw);
        }
        self.below = line
            .strip_prefix("## Items")
            .is_some_and(|r| r.chars().all(char::is_whitespace));
    }

    /// An item line with its checkbox `mark`, kept when the split keeps the item.
    fn item(&mut self, raw: &str, line: &str, mark: u8) {
        let kept = self.keeps(line, mark);
        self.item = Some(kept);
        if !kept {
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

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = "# Strict — every item reviewed\n\n## When to use\n\nShifts that ship.\n\n## Rules\n\n- Review each item.\n\n## Site discipline\n\n- Push nothing.\n";

    #[test]
    fn a_contract_entry_gives_its_sections_without_its_title_or_when_to_use() {
        assert_eq!(
            contract_text(ENTRY),
            "## Rules\n\n- Review each item.\n\n## Site discipline\n\n- Push nothing.\n"
        );
        assert_eq!(contract_text("# Empty\n\n## When to use\n\nNever.\n"), "");
    }

    #[test]
    fn an_open_item_under_a_later_heading_goes_to_the_new_plan_and_leaves_the_shift() {
        let list = "# P\n\n## Items\n\n<!-- one\n  comment -->\n\n- [x] **1. A.** <!-- id: aa11 -->\n\n## Second half\n\n- Note\n  - more\n\n- [ ] **2. B.** <!-- id: bb22 -->\n  - Do it.\n";
        let item = "- [ ] **2. B.** <!-- id: bb22 -->\n  - Do it.\n";
        assert_eq!(
            split_items(list, Split::Open),
            format!("# P\n\n## Items\n\n<!-- one\n  comment -->\n\n## Second half\n\n- Note\n  - more\n\n{item}")
        );
        assert_eq!(
            split_items(list, Split::Rest),
            list.replace(&format!("\n{item}"), "")
        );
        assert_eq!(split_items(list, Split::One("bb22")), item);
    }

    #[test]
    fn a_closed_item_stays_with_the_rest_and_is_not_open_work() {
        let list = "# P\n\n## Items\n\n- [ ] **1. A.** <!-- id: aa11 -->\n  - Closed as already done by the owner on 2026-12-29\n- [ ] **2. B.** <!-- id: bb22 -->\n";
        let closed = "- [ ] **1. A.** <!-- id: aa11 -->\n  - Closed as already done by the owner on 2026-12-29\n";
        let open = "- [ ] **2. B.** <!-- id: bb22 -->\n";
        assert_eq!(
            split_items(list, Split::Open),
            format!("# P\n\n## Items\n\n{open}")
        );
        assert_eq!(
            split_items(list, Split::Rest),
            format!("# P\n\n## Items\n\n{closed}")
        );
    }

    #[test]
    fn the_contract_goes_above_the_gates_and_the_plan_keeps_it() {
        let template = "# Punch List\n\n> The enforced to-do.\n\n## Gates\n\n_None configured._\n\n## Items\n\n<!-- empty -->\n";
        let filled = with_contract(template, &contract_text(ENTRY));
        assert_eq!(
            filled,
            "# Punch List\n\n> The enforced to-do.\n\n## Rules\n\n- Review each item.\n\n## Site discipline\n\n- Push nothing.\n\n## Gates\n\n_None configured._\n\n## Items\n\n<!-- empty -->\n"
        );
        let plan = new_from_template("Night work", &filled);
        assert!(plan.starts_with("# Punch List — Night work\n"));
        assert!(plan.contains("## Rules\n\n- Review each item.\n"));
        assert!(plan.ends_with("_None configured._\n\n## Items\n\n"));
    }

    #[test]
    fn a_template_without_gates_takes_the_contract_above_its_items() {
        assert_eq!(
            with_contract("# P\n\n## Items\n", "## Rules\n\n- One.\n"),
            "# P\n\n## Rules\n\n- One.\n\n## Items\n"
        );
        assert_eq!(with_contract("# P\n", "## Rules\n"), "# P\n\n## Rules\n");
        assert_eq!(with_contract("# P\n\n## Items\n", ""), "# P\n\n## Items\n");
    }
}
