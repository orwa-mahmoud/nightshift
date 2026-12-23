//! The order a plan's open items are proposed in: each one after the items it names as waiting
//! on, the rest in plan order, and any circle of waits named rather than broken.

use super::plan_changes::item_key;
use crate::plan_edit::{called, written_number};
use crate::plan_records::{self, PlanItem};
use crate::punch::ItemState;
use std::collections::{BTreeMap, BTreeSet};

/// One open item in the proposed order. An item is named by its number: the one its title carries,
/// so a moved item keeps its name, else its place in the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub item: String,
    pub number: u64,
    pub title: String,
    /// The open items it waits for.
    pub after: Vec<u64>,
}

/// An open item that waits for one the plan's own order does not give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmet {
    pub item: u64,
    pub waits_for: u64,
    /// Whether the plan holds that one, written after this; false when it holds none.
    pub later: bool,
}

/// A proposed order of the plan's open items, with the circles and unmet waits found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sequence {
    pub order: Vec<Step>,
    pub cycles: Vec<Vec<u64>>,
    pub unmet: Vec<Unmet>,
}

/// The plan's open items in an order that honours each one's `After item N` line, plan order
/// otherwise, each with the open items it waits for. Items that wait on one another in a circle,
/// and any that wait on them, come last, and each circle is named; so is an item that waits for one
/// the plan does not hold or has written later. The plan itself is never rewritten.
#[must_use]
pub fn sequence(plan: &str) -> Sequence {
    let items = plan_records::plan("", plan, None).items;
    let open: BTreeMap<usize, &PlanItem> = items
        .iter()
        .filter(|i| i.state == ItemState::Open)
        .map(|i| (i.number, i))
        .collect();
    let name: BTreeMap<usize, u64> = items
        .iter()
        .map(|i| {
            let place = u64::try_from(i.number).unwrap_or(u64::MAX);
            (i.number, written_number(&i.title).unwrap_or(place))
        })
        .collect();
    let mut out = Sequence::default();
    // The open items each open item waits for, by place.
    let mut waits: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (&n, item) in &open {
        let mut held = BTreeSet::new();
        let body: Vec<&str> = item.body.iter().map(String::as_str).collect();
        for after in crate::item_order::in_body(&body) {
            let place = called(&items, after).map(|i| i.number);
            // Written before an open item it comes after, the plan's own order breaks it.
            let later = place.is_some_and(|a| a > n && open.contains_key(&a));
            if later || place.is_none() {
                out.unmet.push(Unmet {
                    item: name[&n],
                    waits_for: after,
                    later,
                });
            }
            held.extend(place.filter(|a| open.contains_key(a)));
        }
        waits.insert(n, held);
    }
    let mut placed: BTreeSet<usize> = BTreeSet::new();
    let mut order: Vec<usize> = Vec::new();
    while let Some(&n) = open
        .keys()
        .find(|n| !placed.contains(n) && waits[n].iter().all(|w| placed.contains(w)))
    {
        placed.insert(n);
        order.push(n);
    }
    let left: Vec<usize> = open
        .keys()
        .copied()
        .filter(|n| !placed.contains(n))
        .collect();
    let named = |place: &usize| name[place];
    out.cycles = circles(&left, &waits)
        .iter()
        .map(|circle| circle.iter().map(named).collect())
        .collect();
    out.order = order
        .iter()
        .chain(&left)
        .map(|n| Step {
            item: item_key(open[n]),
            number: name[n],
            title: open[n].title.clone(),
            after: waits[n].iter().map(named).collect(),
        })
        .collect();
    out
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
