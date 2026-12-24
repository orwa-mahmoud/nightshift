//! Catalogs: trees of Markdown entries (shift recipes, evidence kinds, gate stacks, edge-case
//! packs) that the plugin ships and the owner extends. The registry says where each one lives and
//! the one check its entries must pass; entries are read with HTML comments taken out.
//!
//! A catalog folder holds entries and folders of entries, to any depth. An entry is `<name>.md`,
//! or a folder `<name>/` holding its general file with one more file per concern beside it. A
//! folder's `README.md` names its group. An entry's key is its path below the catalog folder,
//! segments joined by `/`, whatever the platform.

mod entry;
mod keys;
mod revising;

pub use entry::{
    fact_names, facts, heading, opening, problems, problems_at, prose_lines, shift_item, Text,
};
pub use keys::{
    is_group_name, key_order, key_valid, leaf, locate, nearest, parent, segment_valid, slug,
    Located,
};
pub use revising::revised;

/// The file name, without `.md`, of the entry a folder itself is.
pub const GENERAL: &str = "general";

/// The file name, without `.md`, of the file that names a folder's group.
pub const GROUP: &str = "README";

/// What the line that gives a label its colour opens with.
const COLOR: &str = "Color:";

/// The keys an evidence entry's check block holds, all of them or no block at all.
const CHECK_KEYS: [&str; 3] = ["files", "min", "type"];

/// Whether `text` is a colour a label can have: a name, or six hexadecimal digits after `#`.
fn colour_valid(text: &str) -> bool {
    match text.strip_prefix('#') {
        Some(hex) => hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        None => !text.is_empty() && text.bytes().all(|b| b.is_ascii_lowercase()),
    }
}

/// The first line of `text` that opens with `name`, without it.
fn named_line(text: &str, name: &str) -> Option<String> {
    let mut t = Text::new();
    text.split_terminator('\n').find_map(|raw| {
        let line = t.line(raw)?;
        line.strip_prefix(name)
            .map(|v| v.trim_matches([' ', '\t']).to_owned())
    })
}

/// One registry row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub name: String,
    pub shipped: String,
    pub template: String,
    pub order: String,
    pub rule: String,
    pub legacy_project: String,
    pub legacy_user: String,
    pub legacy_paths: String,
    pub legacy_template: String,
}

/// The registry's rows, in its order.
#[must_use]
pub fn registry(text: &str) -> Vec<Catalog> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() < 9 {
                return None;
            }
            let cell = |i: usize| {
                if c[i] == "-" {
                    String::new()
                } else {
                    c[i].to_owned()
                }
            };
            Some(Catalog {
                name: c[0].to_owned(),
                shipped: c[1].to_owned(),
                template: c[2].to_owned(),
                order: c[3].to_owned(),
                rule: cell(4),
                legacy_project: cell(5),
                legacy_user: cell(6),
                legacy_paths: cell(7),
                legacy_template: cell(8),
            })
        })
        .collect()
}

/// A folder of a catalog tree: its key and the title its group carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub key: String,
    pub title: String,
}

/// Where a top-level entry belongs in a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The key it takes.
    At(String),
    /// Several places match, so none is chosen.
    Among(Vec<String>),
    Nowhere,
}

fn one(mut found: Vec<String>) -> Place {
    found.sort_by(|a, b| key_order(a, b));
    found.dedup();
    match found.len() {
        0 => Place::Nowhere,
        1 => Place::At(found.remove(0)),
        _ => Place::Among(found),
    }
}

/// Where the top-level entry `key`, titled `title`, belongs among a tree's nested entry keys and
/// folders. An entry or folder of the same name takes it at that path, where it replaces the one
/// already there. Otherwise the folder its title names takes it as one more entry inside.
#[must_use]
pub fn place(key: &str, title: &str, nested: &[String], folders: &[Folder]) -> Place {
    let named = one(nested
        .iter()
        .map(String::as_str)
        .chain(folders.iter().map(|f| f.key.as_str()))
        .filter(|k| k.contains('/') && leaf(k) == key)
        .map(str::to_owned)
        .collect());
    if named != Place::Nowhere {
        return named;
    }
    let wanted = slug(title);
    if wanted.is_empty() {
        return Place::Nowhere;
    }
    match one(folders
        .iter()
        .filter(|f| leaf(&f.key) == wanted || slug(&f.title) == wanted)
        .map(|f| f.key.clone())
        .collect())
    {
        Place::At(folder) => Place::At(format!("{folder}/{key}")),
        other => other,
    }
}

/// Where a gates entry sorts: stack (or none) first, then plugin, then fallback.
#[must_use]
pub fn rank(text: &str) -> u8 {
    match text
        .lines()
        .find_map(|l| l.strip_prefix("Match:"))
        .map(|v| v.trim_start_matches([' ', '\t']))
    {
        Some("plugin") => 1,
        Some("fallback") => 2,
        _ => 0,
    }
}

/// An evidence kind's check block: the file pattern, the minimum count and the type.
#[must_use]
pub fn evidence_block(text: &str) -> Option<(String, String, String)> {
    let mut t = Text::new();
    let (mut on, mut files, mut min, mut kind) = (false, None, None, None);
    let value = |line: &str| {
        line.split_once(':')
            .map(|(_, v)| v.trim_start_matches([' ', '\t']).to_owned())
    };
    for raw in text.split_terminator('\n') {
        let Some(line) = t.line(raw) else { continue };
        if line
            .strip_prefix("```evidence-check")
            .is_some_and(|r| r.chars().all(char::is_whitespace))
        {
            on = true;
            continue;
        }
        if on
            && line
                .strip_prefix("```")
                .is_some_and(|r| r.chars().all(char::is_whitespace))
        {
            break;
        }
        if on && line.starts_with("files:") {
            files = value(&line);
        } else if on && line.starts_with("min:") {
            min = value(&line);
        } else if on && line.starts_with("type:") {
            kind = value(&line);
        }
    }
    (files.is_some() || min.is_some() || kind.is_some()).then(|| {
        (
            files.unwrap_or_default(),
            min.unwrap_or_default(),
            kind.unwrap_or_default(),
        )
    })
}

/// A shift recipe as the index lists it: `slug<TAB>ending<TAB>title<TAB>summary`. The H1 is
/// `title — ending — summary`; with no summary there, the first line of prose stands in.
#[must_use]
pub fn shift_line(slug: &str, text: &str) -> String {
    let mut reader = Text::new();
    let (mut seen, mut title, mut ending, mut summary) =
        (false, String::new(), String::new(), String::new());
    for raw in text.lines() {
        let Some(line) = reader.line(raw) else {
            continue;
        };
        if !seen {
            if let Some(head) = line.strip_prefix("# ") {
                seen = true;
                let parts: Vec<&str> = head.split(" — ").collect();
                (*parts.first().unwrap_or(&"")).clone_into(&mut title);
                (*parts.get(1).unwrap_or(&"")).clone_into(&mut ending);
                summary = parts
                    .iter()
                    .skip(2)
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" - ");
            }
            continue;
        }
        let prose = line
            .chars()
            .next()
            .is_some_and(|c| c != '#' && !c.is_whitespace());
        if summary.is_empty() && prose {
            summary = line;
        }
    }
    let flat = |s: &str| s.replace('\t', " ");
    format!(
        "{slug}\t{}\t{}\t{}",
        flat(&ending),
        flat(&title),
        flat(&summary)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_alone_cannot_supply_an_entry() {
        for rule in ["shift", "match", "label", "fence:evidence-check", "-"] {
            for draft in [
                "",
                " \t\r\n",
                "# Title\n",
                "# Title\n## Cases\n<!-- notes -->",
            ] {
                assert_ne!(problems_at(draft, rule), Vec::new(), "{rule}: {draft:?}");
            }
        }
        for (rule, draft) in [
            ("match", "# Go\nMatch: stack"),
            ("label", "# Urgent\nColor: red"),
            (
                "fence:evidence-check",
                "# UI\n```evidence-check\nfiles: *.png\nmin: 1\ntype: image\n```",
            ),
        ] {
            assert_ne!(problems_at(draft, rule), Vec::new());
            assert_eq!(
                problems_at(&format!("{draft}\nCheck for overflow."), rule),
                Vec::new()
            );
        }
        assert_eq!(problems_at("Check for overflow.", "-"), Vec::new());
        assert_eq!(
            problems_at("```sh\nmake test\n```\nMatch: stack", "match"),
            Vec::new()
        );
    }

    #[test]
    fn the_item_copied_into_the_plan_needs_its_own_verification() {
        let shift = "# Run — finite\n```text\nVerify: discarded\n- [ ] **Run.**\n  - Verify: <!-- empty -->\n```";
        let later = "```text\n- [ ] **Later.**\n  - Verify: run tests\n```";
        assert_ne!(
            problems_at(&format!("{shift}\n{later}"), "shift"),
            Vec::new()
        );
        assert_eq!(
            problems_at(&shift.replace("<!-- empty -->", "run tests"), "shift"),
            Vec::new()
        );
    }

    #[test]
    fn a_problem_names_its_line_and_a_missing_part_names_none() {
        let entry =
            "# Screens — pages\n\n```evidence-check\nfiles: *.png\nmin: zero\ntype: image\n```\n";
        assert_eq!(
            problems_at(entry, "fence:evidence-check"),
            vec![(
                Some(5),
                "invalid min: it is a whole number, 1 or more".to_owned()
            )]
        );
        assert_eq!(
            problems_at("# Go — go.mod\n\nprose\n", "match"),
            vec![(None, "missing match".to_owned())]
        );
        assert_eq!(
            problems_at(
                "# Go — go.mod\n\nMatch: stack\nRun go test ./...\n",
                "match"
            ),
            Vec::new()
        );
    }

    #[test]
    fn the_opening_is_the_first_sections_first_paragraph() {
        let entry = "# Name — finite — sum\n\nintro\n\n## When to use\n\nWhen the build\nis slow.\n\nMore.\n\n## Item\n\nx\n";
        assert_eq!(opening(entry), "When the build is slow.");
        assert_eq!(opening("# Name\n\nprose only\n"), "");
    }

    #[test]
    fn a_form_sets_the_heading_and_the_facts_and_leaves_the_rest() {
        let shift = "# Old — finite — was\n\n## When to use\n\nAlways.\n";
        assert_eq!(
            revised(shift, "shift", "New", "now", &[]),
            "# New — finite — now\n\n## When to use\n\nAlways.\n"
        );
        let open = [("ending".to_owned(), "open-ended".to_owned())];
        assert!(
            revised(shift, "shift", "New", "now", &open).starts_with("# New — open-ended — now\n")
        );
        let gate = "# Go — go.mod\n\n## Detect\n\nMatch: stack\n";
        let plugin = [("match".to_owned(), "plugin".to_owned())];
        assert_eq!(
            revised(gate, "match", "Go", "", &plugin),
            "# Go\n\n## Detect\n\nMatch: plugin\n"
        );
        let kind = "# S — p\n\n```evidence-check\nfiles: *.png\nmin: 1\ntype: image\n```\n";
        let two = [("min".to_owned(), "2".to_owned())];
        assert_eq!(
            revised(kind, "fence:evidence-check", "S", "p", &two),
            "# S — p\n\n```evidence-check\nfiles: *.png\nmin: 2\ntype: image\n```\n"
        );
        let bare = "# S — p\n\nprose\n";
        let all = [
            ("files".to_owned(), "*.txt".to_owned()),
            ("min".to_owned(), "1".to_owned()),
            ("type".to_owned(), "text".to_owned()),
        ];
        let added = revised(bare, "fence:evidence-check", "S", "p", &all);
        assert!(
            problems_at(&added, "fence:evidence-check").is_empty(),
            "{added}"
        );
        assert_eq!(
            facts(&added, "fence:evidence-check"),
            vec![
                ("files", "*.txt".to_owned()),
                ("min", "1".to_owned()),
                ("type", "text".to_owned())
            ]
        );
    }

    #[test]
    fn a_form_takes_out_only_what_an_entry_may_go_without() {
        let empty = |names: &[&str]| -> Vec<(String, String)> {
            names
                .iter()
                .map(|n| ((*n).to_owned(), String::new()))
                .collect()
        };
        let label = "# Urgent\n\nColor: red\nNow.\n";
        assert_eq!(
            revised(label, "label", "Urgent", "", &empty(&["color"])),
            "# Urgent\n\nNow.\n"
        );
        let kind =
            "# S — p\n\nLook.\n```evidence-check\nfiles: *.png\nmin: 1\ntype: image\n```\nAgain.\n";
        let rule = "fence:evidence-check";
        assert_eq!(
            revised(kind, rule, "S", "p", &empty(&CHECK_KEYS)),
            "# S — p\n\nLook.\nAgain.\n"
        );
        // Half a check is none: what is left stays whole.
        assert_eq!(revised(kind, rule, "S", "p", &empty(&["min"])), kind);
        let gate = "# Go\n\nMatch: stack\n";
        assert_eq!(
            revised(gate, "match", "Go", "", &empty(&["match"])),
            gate,
            "a gate cannot go without its match"
        );
    }

    #[test]
    fn a_shift_entrys_ready_item_is_its_boxed_text_block() {
        let entry = "# N — finite — s\n\n```text\nnotes\n```\n\n## Item\n\n```text\n- [ ] **Do it.**\n  - Verify: `make test`\n```\n";
        assert_eq!(
            shift_item(entry, "ab12").as_deref(),
            Some("- [ ] **Do it.** <!-- id: ab12 -->\n  - Verify: `make test`\n")
        );
        assert_eq!(shift_item("# N — finite — s\n", "ab12"), None);
    }

    #[test]
    fn the_facts_are_what_each_rule_reads() {
        assert_eq!(
            facts("# Name — open-ended — sum\n", "shift"),
            vec![("ending", "open-ended".to_owned())]
        );
        assert_eq!(
            facts("# Go — go.mod\n\nMatch: plugin\n", "match"),
            vec![("match", "plugin".to_owned())]
        );
        assert_eq!(
            facts(
                "# S — p\n\n```evidence-check\nfiles: *.png\nmin: 2\ntype: image\n```\n",
                "fence:evidence-check"
            ),
            vec![
                ("files", "*.png".to_owned()),
                ("min", "2".to_owned()),
                ("type", "image".to_owned())
            ]
        );
        assert_eq!(facts("# Pack — items\n", "-"), Vec::new());
    }

    #[test]
    fn a_key_is_a_path_of_well_formed_segments() {
        for key in ["php", "languages/php/laravel", "product/ui-2"] {
            assert!(key_valid(key), "{key}");
        }
        for key in [
            "",
            "Php",
            "languages//php",
            "/php",
            "php/",
            "languages/general",
            "languages/readme",
            "a--b",
            "../php",
            "languages\\php",
        ] {
            assert!(!key_valid(key), "{key}");
        }
    }

    #[test]
    fn a_folders_entries_sort_after_it_and_together() {
        let mut keys = vec!["php-tools", "php/laravel", "php", "go"];
        keys.sort_by(|a, b| key_order(a, b));
        assert_eq!(keys, ["go", "php", "php/laravel", "php-tools"]);
    }

    #[test]
    fn a_name_finds_its_key_by_its_last_segments() {
        let keys = ["ui", "product/ui", "languages/php", "a/rails", "b/rails"];
        assert_eq!(locate(&keys, "ui"), Located::Key("ui".into()));
        assert_eq!(locate(&keys, "php"), Located::Key("languages/php".into()));
        assert_eq!(
            locate(&keys, "rails"),
            Located::Among(vec!["a/rails".into(), "b/rails".into()])
        );
        assert_eq!(locate(&keys, "hp"), Located::Missing);
    }

    #[test]
    fn a_missing_key_falls_back_to_the_nearest_one_above() {
        let with = ["languages/php", "languages/php/laravel"];
        assert_eq!(
            nearest(&with, "php/laravel"),
            Located::Key("languages/php/laravel".into())
        );
        let without = ["languages/php"];
        assert_eq!(
            nearest(&without, "php/laravel"),
            Located::Key("languages/php".into())
        );
        assert_eq!(nearest(&without, "ruby/rails"), Located::Missing);
    }

    #[test]
    fn a_top_level_entry_is_placed_by_its_name_then_by_its_title() {
        let nested = vec!["languages/php".to_owned(), "product/ui/motion".to_owned()];
        let folders = vec![
            Folder {
                key: "languages".into(),
                title: "Languages".into(),
            },
            Folder {
                key: "languages/php".into(),
                title: "PHP".into(),
            },
            Folder {
                key: "product/ui".into(),
                title: "User interface".into(),
            },
            Folder {
                key: "legacy/php".into(),
                title: "Old PHP".into(),
            },
        ];
        assert_eq!(
            place("motion", "Motion", &nested, &folders),
            Place::At("product/ui/motion".into())
        );
        assert_eq!(
            place("screens", "User interface", &nested, &folders),
            Place::At("product/ui/screens".into())
        );
        assert_eq!(
            place("php", "PHP", &nested, &folders),
            Place::Among(vec!["languages/php".into(), "legacy/php".into()])
        );
        assert_eq!(
            place("oddball", "Oddball", &nested, &folders),
            Place::Nowhere
        );
        assert_eq!(place("untitled", "", &nested, &folders), Place::Nowhere);
    }
}
