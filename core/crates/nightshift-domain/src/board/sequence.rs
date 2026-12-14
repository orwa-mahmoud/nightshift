//! The order a plan's open items are proposed in: each one after the items it names as waiting
//! on, the rest in plan order, and any circle of waits named rather than broken.

use super::plan_changes::item_key;
use crate::plan_records::{self, PlanItem};
use crate::punch::ItemState;
use std::collections::{BTreeMap, BTreeSet};

/// One open item in the proposed order, and why it goes there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub item: String,
    pub title: String,
    pub reason: String,
}

/// A proposed order of the plan's open items, with the cycles and unmet dependencies found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sequence {
    pub order: Vec<Step>,
    pub cycles: Vec<Vec<String>>,
    /// Each item that names one the plan does not hold, and the number it names.
    pub unmet: Vec<(String, String)>,
}

/// `1`, `1 and 2`, `1, 2 and 3`.
fn joined(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn items_named(numbers: &[usize]) -> String {
    let words: Vec<String> = numbers.iter().map(usize::to_string).collect();
    if words.len() == 1 {
        format!("item {}", words[0])
    } else {
        format!("items {}", joined(&words))
    }
}

/// The reason given to an item that names no item to come after.
pub const NO_DEPENDENCY: &str = "no dependency: plan order";

/// The plan's open items in an order that honours each one's `After item N` line, plan order
/// otherwise; each with its reason. Items that wait on one another in a circle, and any that wait
/// on them, come last, and each circle is named; an item that names one the plan does not hold is
/// named too. The plan itself is never rewritten.
#[must_use]
pub fn sequence(plan: &str) -> Sequence {
    let items = plan_records::plan("", plan, None).items;
    let numbers: BTreeSet<usize> = items.iter().map(|i| i.number).collect();
    let open: BTreeMap<usize, &PlanItem> = items
        .iter()
        .filter(|i| i.state == ItemState::Open)
        .map(|i| (i.number, i))
        .collect();
    // An item is named by the number its title carries, so a moved item keeps its name; by its
    // place when its title carries none.
    let mut called: BTreeMap<u64, usize> = BTreeMap::new();
    for i in &items {
        if let Ok(n) = crate::punch::item_number(&i.title).parse::<u64>() {
            called.entry(n).or_insert(i.number);
        }
    }
    let resolve = |after: u64| {
        called.get(&after).copied().or_else(|| {
            usize::try_from(after)
                .ok()
                .filter(|a| numbers.contains(a) && !called.values().any(|c| c == a))
        })
    };
    // What each place is called in a reason: the number its title carries, or the place.
    let name: BTreeMap<usize, usize> = items
        .iter()
        .map(|i| {
            let n = crate::punch::item_number(&i.title)
                .parse()
                .unwrap_or(i.number);
            (i.number, n)
        })
        .collect();
    let called_as = |places: &[usize]| -> String {
        items_named(&places.iter().map(|p| name[p]).collect::<Vec<_>>())
    };
    let mut out = Sequence::default();
    // Each open item's named items that the plan holds, and of those the open ones it waits for.
    let mut named: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut waits: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (n, item) in &open {
        let held = held_after(item, *n, &open, &resolve, &mut out.unmet);
        waits.insert(
            *n,
            held.iter()
                .copied()
                .filter(|a| open.contains_key(a))
                .collect(),
        );
        named.insert(*n, held);
    }
    let mut placed: BTreeSet<usize> = BTreeSet::new();
    loop {
        let next = open
            .keys()
            .find(|n| !placed.contains(n) && waits[n].iter().all(|w| placed.contains(w)));
        let Some(&n) = next else { break };
        placed.insert(n);
        let reason = if named[&n].is_empty() {
            NO_DEPENDENCY.to_owned()
        } else {
            format!("after {}", called_as(&named[&n]))
        };
        out.order.push(Step {
            item: item_key(open[&n]),
            title: open[&n].title.clone(),
            reason,
        });
    }
    let left: Vec<usize> = open
        .keys()
        .copied()
        .filter(|n| !placed.contains(n))
        .collect();
    let found = circles(&left, &waits);
    for n in left {
        let reason = match found.iter().find(|c| c.contains(&n)) {
            Some(circle) => format!("in a cycle: {}", called_as(circle)),
            None => format!("waits on a cycle: after {}", called_as(&named[&n])),
        };
        out.order.push(Step {
            item: item_key(open[&n]),
            title: open[&n].title.clone(),
            reason,
        });
    }
    out.cycles = found
        .into_iter()
        .map(|c| c.iter().map(|n| item_key(open[n])).collect())
        .collect();
    out
}

/// The places an open item at place `n` names in its `After item N` lines, sorted and once each.
/// A name the plan does not hold, or an open item placed after this one, is unmet.
fn held_after(
    item: &PlanItem,
    n: usize,
    open: &BTreeMap<usize, &PlanItem>,
    resolve: &dyn Fn(u64) -> Option<usize>,
    unmet: &mut Vec<(String, String)>,
) -> Vec<usize> {
    let body: Vec<&str> = item.body.iter().map(String::as_str).collect();
    let mut held = Vec::new();
    for after in crate::item_order::in_body(&body) {
        match resolve(after) {
            // Written before an open item it comes after, the plan's own order breaks it.
            Some(a) if a > n && open.contains_key(&a) => {
                unmet.push((item_key(item), after.to_string()));
                held.push(a);
            }
            Some(a) => held.push(a),
            None => unmet.push((item_key(item), after.to_string())),
        }
    }
    held.sort_unstable();
    held.dedup();
    held
}

/// The circles among `left`: each set of items that wait on one another, by number, in plan
/// order, an item that waits on itself included.
fn circles(left: &[usize], waits: &BTreeMap<usize, BTreeSet<usize>>) -> Vec<Vec<usize>> {
    let reaches = |from: usize| -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<usize> = waits.get(&from).into_iter().flatten().copied().collect();
        while let Some(n) = stack.pop() {
            if seen.insert(n) {
                stack.extend(waits.get(&n).into_iter().flatten().copied());
            }
        }
        seen
    };
    let reach: BTreeMap<usize, BTreeSet<usize>> = left.iter().map(|&n| (n, reaches(n))).collect();
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut taken = BTreeSet::new();
    for &n in left {
        if taken.contains(&n) || !reach[&n].contains(&n) {
            continue;
        }
        let circle: Vec<usize> = left
            .iter()
            .copied()
            .filter(|m| reach[&n].contains(m) && reach[m].contains(&n))
            .collect();
        taken.extend(circle.iter().copied());
        out.push(circle);
    }
    out
}
