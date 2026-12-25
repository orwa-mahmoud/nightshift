//! The moves of a migration as pairs of paths: which carries which, where one lands, and in what order.

use nightshift_domain::migrate::Record;

use super::glob_match;

/// Moves of state paths, `(from, to)`, in the order they are made.
pub(super) type Moves = [(String, String)];

/// What follows `cur` in `now`: empty when they are the same path, `/rest` when `now` lies
/// inside `cur`, else `None`.
pub(super) fn inside_of(now: &str, cur: &str) -> Option<String> {
    if now == cur {
        return Some(String::new());
    }
    now.strip_prefix(&format!("{cur}/"))
        .map(|rest| format!("/{rest}"))
}

/// `name` inside the state-relative folder `parent`, the state root when `parent` is empty.
pub(super) fn under(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// The part of `name` the `*` of `lead*suffix` stands for: `None` when `name` does not match,
/// matches with nothing, or is a dot name a pattern with no lead would pick up.
pub(super) fn instance<'n>(name: &'n str, lead: &str, suffix: &str) -> Option<&'n str> {
    if lead.is_empty() && name.starts_with('.') {
        return None;
    }
    let inst = name.strip_prefix(lead)?.strip_suffix(suffix)?;
    (!inst.is_empty()).then_some(inst)
}

/// Whether `rel` is one of `list`'s paths, a `*` path matching as a pattern.
pub(super) fn named(rel: &str, list: &[String]) -> bool {
    list.iter().any(|p| {
        if p.contains('*') {
            glob_match(p, rel)
        } else {
            p == rel
        }
    })
}

/// Where `p` is once this run's moves are made.
pub(super) fn carried_first(moves: &Moves, p: &str) -> String {
    for (src, dst) in moves {
        if p == src {
            return dst.clone();
        }
        if let Some(rest) = p.strip_prefix(&format!("{src}/")) {
            return format!("{dst}/{rest}");
        }
    }
    p.to_owned()
}

/// Whether a folder move already planned takes `from` to `to`.
pub(super) fn carried_by(moves: &Moves, from: &str, to: &str) -> bool {
    moves.iter().any(|(src, dst)| {
        from.strip_prefix(&format!("{src}/"))
            .is_some_and(|rest| to == format!("{dst}/{rest}"))
    })
}

/// The path whose planned move puts something at `to`.
pub(super) fn landing(moves: &Moves, to: &str) -> Option<String> {
    moves.iter().find_map(|(src, dst)| {
        if to == dst {
            return Some(src.clone());
        }
        to.strip_prefix(&format!("{dst}/"))
            .map(|rest| format!("{src}/{rest}"))
    })
}

/// `(where it is before the first move, where it ends)` for every move of `moves`, made one
/// after another in their order.
pub(super) fn composed(moves: &Moves) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (from, to) in moves {
        let first = before(&out, from);
        for e in &mut out {
            if let Some(rest) = inside_of(&e.1, from) {
                e.1 = format!("{to}{rest}");
            }
        }
        out.push((first, to.clone()));
    }
    out
}

/// Where `path`, as it is once the moves of `map` are made, was before them.
pub(super) fn before(map: &Moves, path: &str) -> String {
    map.iter()
        .filter_map(|(o, f)| inside_of(path, f).map(|rest| (f.len(), format!("{o}{rest}"))))
        .max_by_key(|(n, _)| *n)
        .map_or_else(|| path.to_owned(), |(_, p)| p)
}

/// The key-by-key moves, each planned from where its file is now, put in an order they can be
/// made in one after another: a file moves out of a folder before the folder itself moves, the
/// deepest source first. `records` holds their `move` records, in the same order as `moves`.
pub(super) fn inner_first(moves: &mut [(String, String)], records: &mut [Record]) {
    let depth = |p: &str| p.matches('/').count();
    moves.sort_by_key(|(from, _)| std::cmp::Reverse(depth(from)));
    let mut sorted = moves.iter();
    for r in records.iter_mut() {
        if let Record::Move(a, b) = r {
            if let Some((from, to)) = sorted.next() {
                a.clone_from(from);
                b.clone_from(to);
            }
        }
    }
}

/// The moves and catalog sorts a plan makes, in its order.
pub(super) fn planned_moves(plan: &[Record]) -> Vec<(String, String)> {
    plan.iter()
        .filter_map(|r| match r {
            Record::Move(a, b) | Record::Sort(a, b) => Some((a.clone(), b.clone())),
            _ => None,
        })
        .collect()
}
