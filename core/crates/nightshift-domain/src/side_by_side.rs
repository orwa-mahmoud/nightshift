//! Which items of a plan can be worked at the same time: what each waits for, and the files it
//! names. What an item does not say is not guessed; it is told apart as not enough to tell.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::item_order;
use crate::plan_edit;
use crate::plan_records::PlanItem;
use crate::punch::ItemState;

/// An item's own line that names the files it touches.
pub const TOUCHES: &str = "Touches";

static TOUCHES_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s+- Touches:\s*(.+)$").expect("compiles"));
static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`\s]+)`").expect("compiles"));
/// A path written in plain words: a folder, then a file with an extension.
static PLAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[\s(])((?:[\w.@-]+/)+[\w.@-]+\.[A-Za-z][A-Za-z0-9]{0,7})(?:$|[\s),.;:])")
        .expect("compiles")
});
static FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[\w.@*-]+/)*(?:[\w.@*-]+\.[A-Za-z][A-Za-z0-9]{0,7}|[\w.@*-]+/)$")
        .expect("compiles")
});

/// A path as two items can be compared by it.
fn plain(path: &str) -> Option<String> {
    let path = path.trim().trim_start_matches("./");
    (FILE.is_match(path) && !path.contains("://") && !path.contains("..")).then(|| path.to_owned())
}

/// Whether `path` names a file or a folder inside the project.
#[must_use]
pub fn is_path(path: &str) -> bool {
    plain(path).is_some()
}

/// The files the words of an item name, in the order written: the ones its `Touches:` line says,
/// and the ones its text does.
#[must_use]
pub fn files(item: &PlanItem) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |path: &str| {
        if let Some(path) = plain(path).filter(|p| !out.contains(p)) {
            out.push(path);
        }
    };
    for line in &item.body {
        if let Some(said) = TOUCHES_LINE.captures(line) {
            said[1]
                .split(',')
                .for_each(|p| add(p.trim().trim_matches('`')));
        }
    }
    let what = format!(
        "{}\n{}",
        item.title,
        plan_edit::parts(&item.body).what.unwrap_or_default()
    );
    for found in QUOTED.captures_iter(&what) {
        add(&found[1]);
    }
    for found in PLAIN.captures_iter(&what) {
        add(&found[1]);
    }
    out
}

/// The words of the line that says which files an item touches.
///
/// # Errors
/// One of them is no path in the project; the words say so.
pub fn words(files: &[String]) -> Result<String, String> {
    if let Some(wrong) = files.iter().find(|f| !is_path(f)) {
        return Err(format!(
            "{wrong:?} is no path in the project: write each file an item touches as src/app.ts or docs/, with commas between them."
        ));
    }
    let names: Vec<String> = files.iter().map(|f| format!("`{f}`")).collect();
    Ok(names.join(", "))
}

/// The paths a person typed, with commas or line ends between them.
#[must_use]
pub fn typed(text: &str) -> Vec<String> {
    text.split([',', '\n'])
        .map(|path| path.trim().trim_matches('`').to_owned())
        .filter(|path| !path.is_empty())
        .collect()
}

/// The path both name: the same one, or one inside the other's folder.
fn common<'a>(a: &'a str, b: &'a str) -> Option<&'a str> {
    if a == b || (b.ends_with('/') && a.starts_with(b)) {
        Some(a)
    } else if a.ends_with('/') && b.starts_with(a) {
        Some(b)
    } else {
        None
    }
}

/// One open item, as far as its place beside the others goes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Beside {
    pub number: u64,
    /// The open items it waits for.
    pub waits_for: Vec<u64>,
    pub files: Vec<String>,
    /// The open items that touch a file it touches too, with those files.
    pub shares: Vec<(u64, Vec<String>)>,
}

/// A plan's open items by how they can be worked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SideBySide {
    pub items: Vec<Beside>,
    /// They wait for nothing and touch nothing another such item touches: all at once.
    pub together: Vec<u64>,
    /// They wait for nothing but touch the same files: each group one after the other.
    pub in_turn: Vec<Vec<u64>>,
    pub waiting: Vec<u64>,
    /// They wait for nothing and name no file: not enough to tell.
    pub unclear: Vec<u64>,
}

/// One open item as it stands beside the others: the open ones it waits for, and the files it
/// touches, `more` included.
fn beside(item: &PlanItem, open: &BTreeSet<u64>, more: &BTreeMap<String, Vec<String>>) -> Beside {
    let body: Vec<&str> = item.body.iter().map(String::as_str).collect();
    let number = item.number as u64;
    let mut files = files(item);
    for path in item.id.iter().filter_map(|id| more.get(id)).flatten() {
        if let Some(path) = plain(path).filter(|p| !files.contains(p)) {
            files.push(path);
        }
    }
    Beside {
        number,
        waits_for: item_order::in_body(&body)
            .into_iter()
            .filter(|n| open.contains(n) && *n != number)
            .collect(),
        files,
        shares: Vec::new(),
    }
}

/// The files each of `all` shares with `mine`, by the other's number.
fn shared(mine: &Beside, all: &[Beside]) -> Vec<(u64, Vec<String>)> {
    let with = |other: &Beside| -> BTreeSet<String> {
        mine.files
            .iter()
            .flat_map(|a| other.files.iter().filter_map(|b| common(a, b)))
            .map(str::to_owned)
            .collect()
    };
    all.iter()
        .filter(|other| other.number != mine.number)
        .map(|other| (other.number, with(other)))
        .filter(|(_, files)| !files.is_empty())
        .map(|(number, files)| (number, files.into_iter().collect()))
        .collect()
}

/// `first` and every item it shares files with, directly or through another: `near` gives the ones
/// beside one item.
fn group(first: u64, near: impl Fn(u64) -> Vec<u64>) -> BTreeSet<u64> {
    let mut group = BTreeSet::from([first]);
    let mut next = near(first);
    while let Some(other) = next.pop() {
        if group.insert(other) {
            next.extend(near(other));
        }
    }
    group
}

/// How the open items of `items` can be worked. `more` adds files to an item by its id, such as
/// the ones an agent expects it to touch.
#[must_use]
pub fn of(items: &[PlanItem], more: &BTreeMap<String, Vec<String>>) -> SideBySide {
    let open = || items.iter().filter(|i| i.state == ItemState::Open);
    let numbers: BTreeSet<u64> = open().map(|i| i.number as u64).collect();
    let mut all: Vec<Beside> = open().map(|item| beside(item, &numbers, more)).collect();
    let shares: Vec<_> = all.iter().map(|mine| shared(mine, &all)).collect();
    for (item, shares) in all.iter_mut().zip(shares) {
        item.shares = shares;
    }
    let free: BTreeSet<u64> = all
        .iter()
        .filter(|i| i.waits_for.is_empty() && !i.files.is_empty())
        .map(|i| i.number)
        .collect();
    let near = |n: u64| -> Vec<u64> {
        all.iter()
            .filter(|i| i.number == n)
            .flat_map(|i| i.shares.iter().map(|(other, _)| *other))
            .filter(|other| free.contains(other))
            .collect()
    };
    let mut out = SideBySide::default();
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    for item in &all {
        let n = item.number;
        if !item.waits_for.is_empty() {
            out.waiting.push(n);
        } else if item.files.is_empty() {
            out.unclear.push(n);
        } else if !seen.contains(&n) {
            let group = group(n, near);
            seen.extend(&group);
            if group.len() == 1 {
                out.together.push(n);
            } else {
                out.in_turn.push(group.into_iter().collect());
            }
        }
    }
    out.items = all;
    out
}

#[cfg(test)]
mod tests {
    use super::{files, of};
    use crate::plan_edit;
    use crate::plan_records::plan;
    use std::collections::BTreeMap;

    const PLAN: &str = "# Punch List — Tides\n\n## Items\n\n- [ ] **1. Write the dawn note.** <!-- id: d1wn -->\n  - Write `notes/dawn.md` as e.g. one line.\n  - Verify: `python3 -m unittest` and `tests/all.py`\n- [ ] **2. Write the noon note.** <!-- id: n2on -->\n  - Write notes/noon.md.\n- [ ] **3. List the dawn note.** <!-- id: l3st -->\n  - Add it to `index.md`.\n- [ ] **4. List the noon note.** <!-- id: l4st -->\n  - Touches: `index.md`, `./links/`\n- [ ] **5. Read it all.** <!-- id: r5ad -->\n  - After items 1 and 4.\n  - Open `index.md`.\n- [ ] **6. Make it calm.** <!-- id: c6lm -->\n  - Softer words.\n- [x] **7. Done.** <!-- id: d7ne -->\n  - `index.md`\n";

    #[test]
    fn independent_items_go_together_and_the_others_say_why_not() {
        let p = plan("tides", PLAN, None);
        let found = of(&p.items, &BTreeMap::new());
        assert_eq!(found.together, [1, 2]);
        assert_eq!(found.in_turn, [vec![3, 4]]);
        assert_eq!(found.waiting, [5]);
        assert_eq!(found.unclear, [6]);
        assert_eq!(found.items[2].shares[0], (4, vec!["index.md".to_owned()]));
        assert_eq!(found.items[4].waits_for, [1, 4]);
    }

    #[test]
    fn the_files_an_item_touches_are_written_on_it_and_nothing_else_moves() {
        let edit = |files: &[&str]| plan_edit::Edit::Touches {
            id: "l4st".into(),
            files: files.iter().map(|f| (*f).to_owned()).collect(),
        };
        let text = plan_edit::apply(PLAN, &edit(&["docs/", "a.md"])).expect("written");
        assert_eq!(
            text,
            PLAN.replace("`index.md`, `./links/`", "`docs/`, `a.md`")
        );
        let text = plan_edit::apply(PLAN, &edit(&[])).expect("written");
        assert_eq!(
            text,
            PLAN.replace("  - Touches: `index.md`, `./links/`\n", "")
        );
        assert!(plan_edit::apply(PLAN, &edit(&["two words"])).is_err());
    }

    #[test]
    fn a_files_folder_and_an_agents_guess_count_and_a_check_does_not() {
        let p = plan("tides", PLAN, None);
        assert_eq!(files(&p.items[0]), ["notes/dawn.md"]);
        assert_eq!(files(&p.items[3]), ["index.md", "links/"]);
        let guess = BTreeMap::from([("c6lm".to_owned(), vec!["notes/".to_owned()])]);
        let found = of(&p.items, &guess);
        assert_eq!(found.in_turn, [vec![1, 2, 6], vec![3, 4]]);
        assert!(found.together.is_empty() && found.unclear.is_empty());
    }
}
