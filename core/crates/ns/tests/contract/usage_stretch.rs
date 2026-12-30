//! Whose the work between two marks is: an item keeps the time and tokens it was worked with, also
//! when its receipt is written only at the end, and items that cannot be told apart say so. The
//! figures of all receipts together stay those of the sessions.

use std::thread::sleep;
use std::time::Duration;

use nightshift_application::host::usage;
use nightshift_application::project::site::Site;
use nightshift_application::receipt::receipt_ledger;
use nightshift_application::receipt::receipts;
use nightshift_application::shift::active;
use nightshift_application::shift::gate_usage;
use nightshift_domain::session_words::{extra, fields};
use nightshift_domain::usage::Reading;

use crate::support::Fixture;

const ONE: &str = "1. One.";
const TWO: &str = "2. Two.";
const THREE: &str = "3. Three.";
const LIST: &str = "# Punch List — night\n\nDate: 2026-12-10\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n- [ ] **3. Three.** <!-- id: cc33 -->\n";

struct Shift {
    f: Fixture,
    site: Site,
    spent: u32,
}

impl Shift {
    fn new(name: &str) -> Self {
        let f = Fixture::new(name);
        f.file("state-version", "5\n");
        f.file("shifts/night/punch-list.md", LIST);
        f.file("shifts/night/runtime/.shift-armed", "");
        f.file("shifts/night/inbox/parking-lot.md", "# Lot\n\n---\n");
        let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
        let mut shift = Self { f, site, spent: 0 };
        gate_usage::sync(&shift.site, &[]).expect("the shift arms");
        gate_usage::start(&shift.site, None).expect("the start is recorded");
        shift.spend(0);
        shift
    }

    /// What follows each tool call.
    fn pulse(&self) {
        gate_usage::sync(&self.site, &[]).expect("the marks catch up");
        gate_usage::switch(&self.site, &active::item(&self.site).unwrap_or_default());
    }

    fn spend(&mut self, input: u32) {
        self.spent += input;
        let fields = format!("input={},output=0", self.spent);
        let reading = Reading {
            host: "codex",
            model: "gpt-5",
            source: "rollout",
            id: "r.jsonl",
            offset: "",
            fields: &fields,
            carry: "",
        };
        usage::record(&self.site, &reading).expect("a reading");
    }

    /// A second and `input` tokens of work.
    fn work(&mut self, input: u32) {
        sleep(Duration::from_millis(1100));
        self.spend(input);
        self.pulse();
    }

    fn write(&self, label: &str, words: &str) {
        let file = receipts::path(&self.site, label, None);
        let kept = crate::support::read_record(&file).unwrap_or_default();
        let section = kept
            .find("<!-- usage -->")
            .map_or("", |at| &kept[at..])
            .split_once("<!-- /usage -->")
            .map_or(String::new(), |(s, _)| format!("{s}<!-- /usage -->\n"));
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder is made");
        crate::support::write_record(&file, format!("# {label}\n\n{section}\n{words}"))
            .expect("it is written");
    }

    fn finish(&self, label: &str) {
        self.write(
            label,
            "## What was delivered\n\nAll of it.\n\n## Outputs\n\nOne commit.\n",
        );
    }

    fn tick(&self, labels: &[&str]) {
        let file = "shifts/night/punch-list.md";
        let path = self.f.project.join(".nightshift").join(file);
        let mut text = crate::support::read_record(path).expect("the list reads");
        for label in labels {
            text = text.replace(&format!("- [ ] **{label}**"), &format!("- [x] **{label}**"));
        }
        self.f.file(file, &text);
    }

    fn data(&self, label: &str) -> String {
        receipt_ledger::session_data(&receipts::path(&self.site, label, None)).expect("it reads")
    }

    fn input(&self, label: &str) -> u32 {
        self.data(label)
            .lines()
            .filter_map(|l| fields(l).get(4)?.parse::<u32>().ok())
            .sum()
    }

    fn seconds(&self, label: &str) -> i64 {
        self.data(label)
            .lines()
            .filter_map(|l| fields(l).get(3)?.parse::<i64>().ok())
            .sum()
    }

    fn all(&self) -> u32 {
        [ONE, TWO, THREE].iter().map(|l| self.input(l)).sum()
    }

    fn cells(&self, label: &str) -> (String, String) {
        let cells = receipt_ledger::usage_cells(&receipts::path(&self.site, label, None));
        (cells.usage, cells.time)
    }
}

#[test]
fn items_whose_receipts_come_last_keep_their_own_figures() {
    let mut s = Shift::new("stretch-last");
    for (label, input) in [(ONE, 100), (TWO, 200), (THREE, 300)] {
        s.work(input);
        s.finish(label);
        s.pulse();
        s.tick(&[label]);
        s.pulse();
    }
    assert_eq!([ONE, TWO, THREE].map(|l| s.input(l)), [100, 200, 300]);
    assert!([ONE, TWO, THREE].iter().all(|l| s.seconds(l) >= 1));
    assert_eq!(s.all(), s.spent);
}

#[test]
fn an_item_finished_before_the_next_ones_receipt_leaves_it_its_work() {
    let mut s = Shift::new("stretch-between");
    s.write(ONE, "In progress: reading.\n");
    s.pulse();
    s.work(100);
    s.finish(ONE);
    s.pulse();
    // The box of the first is ticked only with the second's.
    s.work(200);
    s.finish(TWO);
    s.pulse();
    s.work(10);
    s.tick(&[ONE, TWO]);
    s.pulse();
    assert_eq!((s.input(ONE), s.input(TWO)), (100, 210));
    assert_eq!(s.all(), s.spent);
}

#[test]
fn work_beside_an_item_still_open_is_counted_with_it() {
    let mut s = Shift::new("stretch-open");
    s.write(ONE, "In progress: reading.\n");
    s.pulse();
    s.work(100);
    s.finish(TWO);
    s.pulse();
    s.tick(&[TWO]);
    s.pulse();
    assert_eq!((s.input(ONE), s.input(TWO)), (100, 0));
    // The clock may move on between the last work and the tick: that time is the item's own.
    let words = "counted with “1. One.”";
    let (tokens, time) = s.cells(TWO);
    match s.seconds(TWO) {
        0 => assert_eq!((tokens.as_str(), time.as_str()), (words, words)),
        own => assert_eq!(time, format!("{own}s working · the rest {words}")),
    }
    assert_eq!(s.all(), s.spent);
}

#[test]
fn items_ticked_in_one_step_have_one_figure_and_a_note() {
    let mut s = Shift::new("stretch-step");
    s.work(100);
    s.finish(ONE);
    s.finish(TWO);
    s.tick(&[ONE, TWO, THREE]);
    s.pulse();
    assert_eq!(s.input(ONE), 100);
    let words = "counted with “1. One.”".to_owned();
    for label in [TWO, THREE] {
        assert_eq!(s.cells(label), (words.clone(), words.clone()), "{label}");
        let text =
            crate::support::read_record(receipts::path(&s.site, label, None)).expect("it reads");
        assert!(text.contains(&format!("**Tokens:** {words}")), "{text}");
        assert!(!text.contains(" 0s "), "{text}");
    }
    assert_eq!(s.all(), s.spent);
    let index =
        crate::support::read_record(receipts::dir(&s.site).join("README.md")).expect("index");
    assert_eq!(
        index.matches("counted with “1. One.”").count(),
        4,
        "{index}"
    );
}

#[test]
fn an_item_nobody_took_up_gets_no_part_of_the_next_ones_work() {
    let mut s = Shift::new("stretch-untaken");
    s.work(100);
    s.write(TWO, "In progress: reading.\n");
    s.pulse();
    s.work(50);
    s.finish(TWO);
    s.tick(&[TWO]);
    s.pulse();
    assert_eq!((s.input(ONE), s.input(TWO)), (0, 150));
    assert!(!receipts::path(&s.site, ONE, None).exists());
    assert_eq!(extra(&s.data(TWO), "counted"), "");
}

#[test]
fn the_coordinators_item_keeps_its_time_while_a_builder_works_another() {
    let mut s = Shift::new("stretch-builder");
    s.write(ONE, "In progress: reading.\n");
    s.pulse();
    let from = usage::last_mark_at(&s.site).expect("a mark");
    s.work(100);
    // The Builder of the second item worked all that time, and its receipt came with the merge.
    s.finish(TWO);
    let to = from + 60;
    let row = format!("b1 {from} {to} 60 700 0 ticked cw=0 cr=0 rea=0 paused=0 host=codex/gpt-5 checkpoint=b:1 shift=night-builder-bb22");
    receipt_ledger::add_session(&receipts::path(&s.site, TWO, None), TWO, &row, None)
        .expect("the Builder's session is kept");
    s.tick(&[TWO]);
    s.pulse();
    s.work(50);
    s.finish(ONE);
    s.tick(&[ONE]);
    s.pulse();
    assert_eq!((s.input(ONE), s.input(TWO)), (150, 700));
    assert_eq!(s.all(), s.spent + 700);
    assert_eq!(extra(&s.data(TWO), "counted"), "");
    let index =
        crate::support::read_record(receipts::dir(&s.site).join("README.md")).expect("index");
    let time = s.cells(ONE).1;
    assert!(s.seconds(ONE) >= 2, "{time}");
    let row = index
        .lines()
        .find(|l| l.starts_with("| 1. One."))
        .expect("the item's row");
    assert!(row.contains(&format!("**{time}**")), "{row}");
    assert!(!index.contains("Coordination"), "{index}");
}
