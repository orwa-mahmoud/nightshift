//! The history of a shift's items: each change of an item's words or of its place, with the text before
//! and after it. Its lines stand in the same record as the contract's and the gates' ([`crate::contract_history`]).

use serde_json::{json, Value};

use crate::punch::{list_changes, view_items, ListChange, ViewItem};

/// What the record calls a line that is of an item.
const PART: &str = "item";

/// One step the record keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// The id of the item.
    pub item: String,
    /// Who made it and when, in UTC; `None` where Nightshift itself wrote the text another way without
    /// a change of what it asks.
    pub made: Option<(String, String)>,
    pub before: String,
    pub after: String,
    /// The item's place in the list before and after, from 1, when it was moved.
    pub places: Option<(usize, usize)>,
}

/// One change as a reader is told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Who made it and when; `None` for what changed in steps nobody kept.
    pub made: Option<(String, String)>,
    pub before: String,
    pub after: String,
    pub places: Option<(usize, usize)>,
}

/// The item of `items` a change or a later view names: by its id, else by its title, which is what
/// stands for an item that had no id yet.
fn named<'a>(items: &'a [ViewItem], key: &str, label: &str) -> Option<(usize, &'a ViewItem)> {
    let at = items
        .iter()
        .position(|i| i.key == key)
        .or_else(|| items.iter().position(|i| i.label == label))?;
    Some((at + 1, &items[at]))
}

/// The steps from the view `before` to the view `after`, made by `made`.
#[must_use]
pub fn steps(before: &[String], after: &[String], made: Option<&(String, String)>) -> Vec<Step> {
    let changes = list_changes(before, after);
    let (was, is) = (view_items(before), view_items(after));
    let mut out: Vec<Step> = Vec::new();
    for ListChange { kind, key, label } in &changes {
        let is_moved = kind == "moved";
        if !is_moved && kind != "reworded" {
            continue;
        }
        let (Some((from, old)), Some((to, new))) =
            (named(&was, key, label), named(&is, key, label))
        else {
            continue;
        };
        let places = is_moved.then_some((from, to));
        // An item moved and written anew at once is one step.
        if let Some(step) = out.iter_mut().find(|step| step.item == new.key) {
            step.places = step.places.or(places);
            continue;
        }
        out.push(Step {
            item: new.key.clone(),
            made: made.cloned(),
            before: old.text.clone(),
            after: new.text.clone(),
            places,
        });
    }
    out
}

/// The line of the record for `step`.
#[must_use]
pub fn line(step: &Step) -> String {
    let mut said =
        json!({ "part": PART, "item": step.item, "before": step.before, "after": step.after });
    if let Some((by, at)) = &step.made {
        said["by"] = json!(by);
        said["at"] = json!(at);
    }
    if let Some((from, to)) = step.places {
        said["from"] = json!(from);
        said["to"] = json!(to);
    }
    format!("{said}\n")
}

/// The steps a record holds, in order. A line of another part, or one that was cut short, is passed over.
#[must_use]
pub fn read(record: &str) -> Vec<Step> {
    record
        .lines()
        .filter_map(|line| {
            let said: Value = serde_json::from_str(line).ok()?;
            let words = |key: &str| said.get(key).and_then(Value::as_str).map(str::to_owned);
            let place = |key: &str| usize::try_from(said.get(key)?.as_u64()?).ok();
            (words("part")? == PART).then_some(())?;
            Some(Step {
                item: words("item")?,
                made: words("by").zip(words("at")),
                before: words("before")?,
                after: words("after")?,
                places: place("from").zip(place("to")),
            })
        })
        .collect()
}

/// The text the item `id`, titled `label` now, has in the view `start`; `None` when it was not there.
#[must_use]
pub fn text_in(start: &[String], id: &str, label: &str) -> Option<String> {
    named(&view_items(start), id, label)
        // Another item that has the title by now has an id of its own.
        .filter(|(_, item)| item.key == id || item.key == item.label)
        .map(|(_, item)| item.text.clone())
}

/// The changes of the item `id`, oldest first: the steps kept, and one change of nobody wherever the
/// text moved on without a step: between `start`, the text the shift began with, the steps, and `now`.
#[must_use]
pub fn changes(steps: &[Step], id: &str, start: Option<&str>, now: &str) -> Vec<Change> {
    let unkept = |before: &str, after: &str| Change {
        made: None,
        before: before.to_owned(),
        after: after.to_owned(),
        places: None,
    };
    let mut out = Vec::new();
    let mut known = start;
    for step in steps.iter().filter(|step| step.item == id) {
        if let Some(known) = known.filter(|known| *known != step.before) {
            out.push(unkept(known, &step.before));
        }
        if step.made.is_some() {
            out.push(Change {
                made: step.made.clone(),
                before: step.before.clone(),
                after: step.after.clone(),
                places: step.places,
            });
        }
        known = Some(&step.after);
    }
    if let Some(known) = known.filter(|known| *known != now) {
        out.push(unkept(known, now));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::punch::list_view;

    fn view(items: &[(&str, &str, &str)]) -> Vec<String> {
        let items: Vec<String> = items
            .iter()
            .map(|(id, title, what)| format!("- [ ] **{title}** <!-- id: {id} -->\n  - {what}"))
            .collect();
        list_view(&format!(
            "# Punch List — x\n\n## Items\n\n{}\n",
            items.join("\n")
        ))
    }

    fn by(who: &str) -> (String, String) {
        (who.to_owned(), "2027-01-01T10:00:00Z".to_owned())
    }

    fn text(view: &[String], id: &str) -> String {
        text_in(view, id, "").expect("the item")
    }

    #[test]
    fn each_kept_step_is_a_change_with_its_own_author_and_words() {
        let start = view(&[("aa11", "One.", "Old."), ("bb22", "Two.", "Same.")]);
        let next = view(&[("aa11", "One.", "New."), ("bb22", "Two.", "Same.")]);
        let last = view(&[("bb22", "Two.", "Same."), ("aa11", "One.", "Newer.")]);
        let record: String = steps(&start, &next, Some(&by("Ada")))
            .iter()
            .chain(&steps(&next, &last, Some(&by("hand"))))
            .map(line)
            .collect();
        let kept = read(&format!(
            "{record}{{\"part\":\"gates\",\"text\":\"\"}}\n{{\"part\":\"it"
        ));
        let of = |id: &str| changes(&kept, id, Some(&text(&start, id)), &text(&last, id));
        let one = of("aa11");
        assert_eq!(one.len(), 2, "{one:?}");
        assert_eq!(one[0].made, Some(by("Ada")));
        assert!(one[0].before.contains("Old.") && one[0].after.contains("New."));
        assert_eq!(one[0].places, None);
        assert_eq!(one[1].made, Some(by("hand")));
        assert!(one[1].before.contains("New.") && one[1].after.contains("Newer."));
        assert_eq!(one[1].places, Some((1, 2)));
        let two = of("bb22");
        assert_eq!((two.len(), two[0].places), (1, Some((2, 1))));
        assert_eq!(two[0].before, two[0].after);
    }

    #[test]
    fn a_text_that_moved_on_without_a_step_is_a_change_of_nobody() {
        let made = |before: &str, after: &str, who: Option<&str>| Step {
            item: "aa11".to_owned(),
            made: who.map(by),
            before: before.to_owned(),
            after: after.to_owned(),
            places: None,
        };
        let told = |steps: &[Step], start: Option<&str>, now: &str| {
            changes(steps, "aa11", start, now)
                .into_iter()
                .map(|c| (c.made.map(|(who, _)| who), c.before, c.after))
                .collect::<Vec<_>>()
        };
        let all = |who: Option<&str>, before: &str, after: &str| {
            (who.map(str::to_owned), before.to_owned(), after.to_owned())
        };
        assert_eq!(told(&[], Some("a"), "a"), []);
        assert_eq!(told(&[], None, "a"), []);
        assert_eq!(told(&[], Some("a"), "b"), [all(None, "a", "b")]);
        assert_eq!(
            told(&[made("b", "c", Some("Ada"))], Some("a"), "c"),
            [all(None, "a", "b"), all(Some("Ada"), "b", "c")]
        );
        // What Nightshift wrote another way is no change.
        assert_eq!(told(&[made("a", "b", None)], Some("a"), "b"), []);
    }
}
