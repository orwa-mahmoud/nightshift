//! The shape of drafted items, before they are promoted: what the gate and an item's own definition
//! of done would trip over. It reads the plan, never the work behind a tick, and refuses nothing.

use std::sync::LazyLock;

use regex::Regex;

/// One thing the reading found, in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// An item begins, with its label.
    Item(String),
    /// A finding about the item being read.
    Find(String),
    /// The item's `Budget:` text, to be parsed by the caller.
    Budget(String),
    /// A checkbox no item owns, at this line number.
    Outside(usize),
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|e| panic!("the pattern {pattern} compiles: {e}"))
}

static ITEMS_HEADING: LazyLock<Regex> = LazyLock::new(|| re(r"^##[[:space:]]*Items[[:space:]]*$"));
static RULE: LazyLock<Regex> = LazyLock::new(|| re(r"^--- *$"));
static CHECKABLE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"`[^`]+`|[0-9]|[A-Za-z0-9_-]/[A-Za-z0-9_.-]|\.[A-Za-z][A-Za-z]*|"[^"]+"|'[^']+'|https?://|WHEN .*THEN "#,
    )
});
static OPEN_BOX: LazyLock<Regex> =
    LazyLock::new(|| re(r"^[[:space:]]*-[[:space:]]*\[[[:space:]]\]"));
static ANY_BOX: LazyLock<Regex> = LazyLock::new(|| re(r"^[[:space:]]*-[[:space:]]*\[.\]"));
static ITEM: LazyLock<Regex> = LazyLock::new(|| re(r"^- \[[ xX-]\]"));
static ITEM_PREFIX: LazyLock<Regex> = LazyLock::new(|| re(r"^- \[.\][[:space:]]*"));
static TRAILING_COMMENT: LazyLock<Regex> =
    LazyLock::new(|| re(r"[[:space:]]*<!--.*-->[[:space:]]*$"));
static CLOSED_COMMENT: LazyLock<Regex> = LazyLock::new(|| re(r"<!--.*-->"));
static FENCE: LazyLock<Regex> = LazyLock::new(|| re(r"^[[:space:]]*```"));
static BLANK: LazyLock<Regex> = LazyLock::new(|| re(r"^[[:space:]]*$"));
static INDENTED: LazyLock<Regex> = LazyLock::new(|| re(r"^[[:space:]]+"));
static VERIFY: LazyLock<Regex> = LazyLock::new(|| re(r"^[[:space:]]*- Verify:"));
static COMMIT: LazyLock<Regex> = LazyLock::new(|| re(r"^[[:space:]]*- (Commit|Receipt):"));
static EVIDENCE: LazyLock<Regex> = LazyLock::new(|| re(r"^[[:space:]]*- Evidence:"));
static EVIDENCE_EMPTY: LazyLock<Regex> =
    LazyLock::new(|| re(r"^[[:space:]]*- Evidence:[[:space:]]*$"));
static BUDGET: LazyLock<Regex> = LazyLock::new(|| re(r"^[[:space:]]*- Budget:[[:space:]]*"));

/// A labelled line the item may carry, such as `Verify:` or `Evidence:`, which may continue on
/// lines indented under it.
#[derive(Default)]
struct Field {
    seen: bool,
    /// Its text names something.
    named: bool,
    /// The lines being read now continue it.
    active: bool,
    indent: usize,
}

#[derive(Default)]
struct Item {
    open: bool,
    commit: bool,
    verify: Field,
    evidence: Field,
    budget: Option<String>,
    nested: Vec<usize>,
}

impl Item {
    fn finish(&mut self, out: &mut Vec<Event>) {
        if !self.open {
            return;
        }
        if !self.verify.seen {
            out.push(Event::Find("no Verify: line".into()));
        } else if !self.verify.named {
            out.push(Event::Find(
                "Verify: names no command, path, number or scenario; is it checkable?".into(),
            ));
        }
        if !self.commit {
            out.push(Event::Find("no Commit: line".into()));
        }
        if self.evidence.seen && !self.evidence.named {
            out.push(Event::Find("Evidence: names nothing".into()));
        }
        if let Some(text) = self.budget.take() {
            out.push(Event::Budget(text));
        }
        for at in self.nested.drain(..) {
            out.push(Event::Find(format!(
                "line {at}: a nested checkbox; only the item line may be a box"
            )));
        }
        self.open = false;
    }

    /// An indented line inside the item.
    fn indented(&mut self, line: &str, number: usize) {
        let indent = indent_of(line);
        if self.verify.active && indent > self.verify.indent {
            if CHECKABLE.is_match(line) {
                self.verify.named = true;
            }
            return;
        }
        if self.evidence.active && indent > self.evidence.indent {
            self.evidence.named = true;
            return;
        }
        self.verify.active = false;
        self.evidence.active = false;
        if ANY_BOX.is_match(line) {
            self.nested.push(number);
        } else if VERIFY.is_match(line) {
            self.verify = Field {
                seen: true,
                named: self.verify.named,
                active: true,
                indent,
            };
            let after = &line[line.find("Verify:").unwrap_or(0) + "Verify:".len()..];
            if CHECKABLE.is_match(after) {
                self.verify.named = true;
            }
        } else if COMMIT.is_match(line) {
            self.commit = true;
        } else if EVIDENCE.is_match(line) {
            let named = self.evidence.named || !EVIDENCE_EMPTY.is_match(line);
            self.evidence = Field {
                seen: true,
                named,
                active: true,
                indent,
            };
        } else if BUDGET.is_match(line) {
            self.budget = Some(BUDGET.replace(line, "").into_owned());
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Items,
    Rule,
    All,
}

fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).count()
}

struct Reader {
    scope: Scope,
    on: bool,
    fence: bool,
    comment: bool,
    item: Item,
    out: Vec<Event>,
}

impl Reader {
    /// Fenced code and HTML comments hold no items, but a box written in them still counts.
    /// `true` when the line belonged to one.
    fn in_block(&mut self, line: &str, number: usize) -> bool {
        if self.fence || FENCE.is_match(line) {
            if !self.fence && line.starts_with("```") {
                self.item.finish(&mut self.out);
            }
            if FENCE.is_match(line) {
                self.fence = !self.fence;
            }
            if OPEN_BOX.is_match(line) {
                self.out.push(Event::Outside(number));
            }
            return true;
        }
        if self.comment {
            if OPEN_BOX.is_match(line) {
                self.out.push(Event::Outside(number));
            }
            if line.contains("-->") {
                self.comment = false;
            }
            return true;
        }
        if CLOSED_COMMENT.replace_all(line, "").contains("<!--") {
            if !line.starts_with(char::is_whitespace) {
                self.item.finish(&mut self.out);
            }
            self.comment = true;
            if OPEN_BOX.is_match(line) {
                self.out.push(Event::Outside(number));
            }
            return true;
        }
        false
    }

    fn line(&mut self, line: &str, number: usize) {
        if !self.on {
            self.on = match self.scope {
                Scope::Items => ITEMS_HEADING.is_match(line),
                Scope::Rule => RULE.is_match(line),
                Scope::All => true,
            };
            return;
        }
        if self.scope == Scope::Items && line.starts_with("## ") {
            self.item.finish(&mut self.out);
            self.on = false;
            return;
        }
        if self.in_block(line, number) {
            return;
        }
        if ITEM.is_match(line) {
            self.item.finish(&mut self.out);
            let label = ITEM_PREFIX.replace(line, "");
            self.out.push(Event::Item(
                TRAILING_COMMENT.replace(&label, "").into_owned(),
            ));
            self.item = Item {
                open: true,
                ..Item::default()
            };
        } else if BLANK.is_match(line) {
            self.item.verify.active = false;
            self.item.evidence.active = false;
        } else if self.item.open && INDENTED.is_match(line) {
            self.item.indented(line, number);
        } else {
            self.item.finish(&mut self.out);
            if OPEN_BOX.is_match(line) {
                self.out.push(Event::Outside(number));
            }
        }
    }
}

/// Read the items of a drafting table, plan or punch list into events, in file order.
#[must_use]
pub fn events(text: &str) -> Vec<Event> {
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let scope = if lines.iter().any(|l| ITEMS_HEADING.is_match(l)) {
        Scope::Items
    } else if lines.iter().any(|l| RULE.is_match(l)) {
        Scope::Rule
    } else {
        Scope::All
    };
    let mut reader = Reader {
        scope,
        on: scope == Scope::All,
        fence: false,
        comment: false,
        item: Item::default(),
        out: Vec::new(),
    };
    for (index, line) in lines.iter().enumerate() {
        reader.line(line, index + 1);
    }
    reader.item.finish(&mut reader.out);
    reader.out
}
