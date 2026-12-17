//! The orders Hunt composes and leaves for later: each a `## Work order — <when>` section with its
//! hours and the item Start moves into a shift.

use crate::punch;

/// One parked order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkOrder {
    pub title: String,
    /// What it says under its title.
    pub body: String,
    /// When it was composed, as its heading says.
    pub created: String,
    /// How long the shift runs; empty for one that ends with its list.
    pub hours: String,
}

const HEADING: &str = "## Work order";
const HOURS: &str = "Hours:";
const INDENT: &str = "  ";
/// How long `- [ ]` is.
const BOX: usize = 5;

/// An order's box as its title: without the box, the bold marks and the id.
fn title_of(line: &str) -> String {
    punch::without_id(line)[BOX..]
        .trim()
        .trim_matches('*')
        .trim_end_matches('.')
        .to_owned()
}

/// The hours an order names, or nothing where it says in words that it has none.
fn hours_of(said: &str) -> String {
    Some(said.trim())
        .filter(|s| s.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or_default()
        .to_owned()
}

impl WorkOrder {
    /// Adds a line under its title to its body; `false` for one that is no longer its own.
    fn takes(&mut self, line: &str) -> bool {
        let own = line.starts_with(' ') || line.is_empty();
        if own {
            let words = line
                .strip_prefix(INDENT)
                .unwrap_or_else(|| line.trim_start());
            self.body.push_str(words);
            self.body.push('\n');
        }
        own
    }
}

/// The orders still open in `text`, in the order they were written.
#[must_use]
pub fn parked(text: &str) -> Vec<WorkOrder> {
    let (mut created, mut hours) = (String::new(), String::new());
    let mut out: Vec<WorkOrder> = Vec::new();
    let mut taking = false;
    for line in text.lines().map(|l| l.trim_end_matches('\r')) {
        if let Some(when) = line.strip_prefix(HEADING) {
            when.trim_start_matches([' ', '—', '-', '–'])
                .trim()
                .clone_into(&mut created);
            hours.clear();
            taking = false;
        } else if let Some(said) = line.strip_prefix(HOURS) {
            hours = hours_of(said);
        } else if let Some(state) = punch::box_state(line) {
            taking = state == punch::ItemState::Open;
            if taking {
                out.push(WorkOrder {
                    title: title_of(line),
                    body: String::new(),
                    created: created.clone(),
                    hours: hours.clone(),
                });
            }
        } else if let Some(order) = out.last_mut().filter(|_| taking) {
            taking = order.takes(line);
        }
    }
    for order in &mut out {
        order.body = order.body.trim_matches('\n').to_owned();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_open_order_is_read_with_its_hours_and_lines() {
        let text = "# Work Orders\n\n> Known work.\n\n---\n\n## Work order — 2026-12-10T21:00\nHours: 5\n\n- [ ] **Bug hunt — until the whistle.** <!-- id: ab12 -->\n  - **Owner instructions:** only the API.\n  - Verify: the gate.\n\n## Work order — 2026-12-11\nHours: none — finite\n\n- [x] **Done already.**\n  - Gone.\n- [ ] **Docs drift.**\n";
        assert_eq!(
            parked(text),
            [
                WorkOrder {
                    title: "Bug hunt — until the whistle".into(),
                    body: "- **Owner instructions:** only the API.\n- Verify: the gate.".into(),
                    created: "2026-12-10T21:00".into(),
                    hours: "5".into(),
                },
                WorkOrder {
                    title: "Docs drift".into(),
                    body: String::new(),
                    created: "2026-12-11".into(),
                    hours: String::new(),
                },
            ]
        );
        assert_eq!(parked("# Work Orders\n\n---\n\n(empty)\n"), []);
    }
}
