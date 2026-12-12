//! The morning page's readers give the rows the shell's awk programs give, on the same records:
//! the shift log, the parking lot, the snag log, the work target's history, repeated lines, the
//! opportunity map and the punch list's gates.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::morning_read::{
    building, collapse_repeats, gate_commands, log_lines, parked, review, snags, LogLines, Owner,
};

const FS: &str = "\u{1f}";
const DISPOSITIONS: &str = "fixed|ignored|answered|rejected-because|accepted-tradeoff";

fn programs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift")
}

fn awk(program: &str, vars: &[(&str, &str)], input: &str, files: &[&Path]) -> String {
    let mut cmd = Command::new("awk");
    for (k, v) in vars {
        cmd.arg("-v").arg(format!("{k}={v}"));
    }
    cmd.arg("-f").arg(programs().join(program));
    cmd.args(files);
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("awk runs");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input.as_bytes())
        .expect("the input is written");
    String::from_utf8(child.wait_with_output().expect("awk ends").stdout).expect("utf-8")
}

fn scrubbed(text: &str) -> String {
    nightshift_domain::morning_read::scrub(text)
        .iter()
        .fold(String::new(), |o, l| o + l + "\n")
}

const READ: &str = "runtime/morning-receipt-read.awk";

const LOG: &str = "- 01:00 · shift started\n- 01:05 · revived the session\n- 01:06 · handover: old\n\
- 02:00 · shift started\n- 02:10 · the API down, waiting\n- 02:11 · a stall\tseen\n- 02:12 · install\n\
- 02:20 · punch list changed: added 3\n- 02:30 · usage limit until 03:00\n- 02:40 · handover: left at item 2\n\
- 02:50 · handover: final\n  \n- 03:00 · stopped by owner\n";

#[test]
fn shift_log_lines_match_the_shell() {
    for (op, which) in [
        ("interruptions", LogLines::Interruptions),
        ("handover", LogLines::Handover),
        ("listchanges", LogLines::ListChanges),
    ] {
        for log in [LOG, "- no start line · stalled\n", ""] {
            let theirs = awk(READ, &[("op", op)], &scrubbed(log), &[]);
            let ours = log_lines(log, which)
                .iter()
                .fold(String::new(), |o, l| o + l + "\n");
            assert_eq!(ours, theirs, "{op} of {log:?}");
            assert!(log != LOG || !theirs.is_empty(), "{op} read nothing");
        }
    }
}

const LOT: &str = "# Parking Lot\n\nIntro ignored.\n\n---\n\n- Drop the header · waiting\n  wrapped on\n  - Default: keep it\n\
  - Rollback: put it back\n- Answered one · answered by ada: yes\n- [notice] runtime said so\n\nA paragraph decision\nthat wraps.\n\n\
Filed: [x](y)\n- Filed: [x](y)\n(empty)\n- trailing bullet\n\nafter a blank\n### Keep the export\n\nIt matters.\n- a sub point\n\
**Default:** CSV\n**Rollback:** drop it\n### Rejected thing\nRollback: none · rejected-because no\n### Last one\n- with a bullet\n";

#[test]
fn parked_decisions_match_the_shell() {
    for lot in [LOT, "no rule\n- a · b\n", "---\n"] {
        let theirs = awk(
            READ,
            &[
                ("op", "parked"),
                ("fs", FS),
                ("dot", "·"),
                ("dispositions", DISPOSITIONS),
            ],
            &scrubbed(lot),
            &[],
        );
        let ours = parked(lot, DISPOSITIONS)
            .iter()
            .fold(String::new(), |o, p| {
                o + &format!("E{FS}{}{FS}{}{FS}{}\n", p.title, p.default, p.rollback)
            });
        assert_eq!(ours, theirs, "parked of {lot:?}");
        assert!(
            lot != LOT || theirs.lines().count() >= 4,
            "parked read too little"
        );
    }
}

const SNAGS: &str = "# Snag Log\n\n---\n\n- flake · seen · fixed in abc · 2026-12-12\n\
- open one · evidence · 2026-12-12\n- old one · evidence · ignored · 2026-12-01\n\
- wrapped · evidence\n  more · accepted-tradeoff because · 2026-12-13\n- undated · ev · rejected-because x\n\
Filed: [a](b)\n- last · ev · Fixed later · 2026-12-14\n";

#[test]
fn snags_match_the_shell() {
    for day in ["", "2026-12-12", "2026-12-14"] {
        let theirs = awk(
            READ,
            &[("op", "snags"), ("fs", FS), ("dot", "·"), ("day", day)],
            &scrubbed(SNAGS),
            &[],
        );
        let ours = snags(SNAGS, day)
            .iter()
            .fold(String::new(), |o, (f, d)| o + &format!("{f}{FS}{d}\n"));
        assert_eq!(ours, theirs, "snags since {day:?}");
        assert!(
            !day.is_empty() || theirs.lines().count() >= 3,
            "snags read too little"
        );
    }
}

#[test]
fn review_groups_match_the_shell() {
    let marks = [
        (100_i64, "arm".to_owned()),
        (200, "1. One.".to_owned()),
        (300, "2. Two.".to_owned()),
    ];
    let log = "@@\tabc1\t150\tfirst change\n3\t1\tsrc/a.rs\n-\t-\timg.png\n\n@@\tabc2\t190\tagain\n2\t0\tsrc/a.rs\n\
1\t1\tsrc/b.rs\n@@\tabc3\t250\tsecond\titem\n5\t5\tsrc/c.rs\n@@\tabc4\t50\tbefore arm\n1\t0\tx\n@@\tabc5\t999\tafter all\n4\t4\ty\n";
    let dir = std::env::temp_dir().join(format!("ns-review-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the folder");
    let (m, l) = (dir.join("marks"), dir.join("log"));
    std::fs::write(
        &m,
        marks
            .iter()
            .fold(String::new(), |o, (t, x)| o + &format!("{t}{FS}{x}\n")),
    )
    .expect("marks");
    std::fs::write(&l, log).expect("log");
    let theirs = awk(READ, &[("op", "review"), ("fs", FS)], "", &[&m, &l]);
    std::fs::remove_dir_all(&dir).expect("the folder goes");
    let h = review(&marks, log);
    let mut ours = format!("{}{FS}{}\n", h.first, h.last);
    for g in &h.groups {
        let key = match &g.owner {
            Owner::Item(label) => format!("i{FS}{label}"),
            Owner::Commit { hash, subject } => format!("c{FS}{hash}{FS}{subject}"),
        };
        let row = format!(
            "{}{FS}{}{FS}{}{FS}{}{FS}{}{FS}{key}\n",
            g.lines, g.files, g.added, g.removed, g.commits
        );
        ours.push_str(&row);
    }
    assert_eq!(ours, theirs);
    assert!(
        theirs.lines().count() >= 4,
        "review read too little: {theirs:?}"
    );
}

#[test]
fn repeats_collapse_as_the_shell_collapses_them() {
    let lines: Vec<String> = [
        "2026-12-12 01:00 · revived",
        "2026-12-12 01:05 · revived",
        "2026-12-12 01:09 · revived",
        "2026-12-12 02:00 · stalled",
        "2026-12-13 00:10 · stalled",
        "no stamp here",
        "no stamp here",
        "2026-12-13 00:20 · usage limit",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let input = lines.iter().fold(String::new(), |o, l| o + l + "\n");
    assert!(input.contains("revived"));
    let theirs = awk(
        "lib/morning-receipt-collapse.awk",
        &[("sep", " · ")],
        &input,
        &[],
    );
    let ours = collapse_repeats(&lines)
        .iter()
        .fold(String::new(), |o, l| o + l + "\n");
    assert_eq!(ours, theirs);
}

#[test]
fn the_building_opportunity_matches_the_shell() {
    let map = "# Opportunity map\n\n<!--\n### Example\nStatus: building\nNext: no\n-->\n\
### First\nStatus: candidate\nNext: not this\n### Second\nStatus:  building \nCurrent phase:  verify\nNext: ship it\n\
### Third\nStatus: building\nNext: later\n";
    let raw = awk(
        "lib/morning-receipt-build-next.awk",
        &[("tab", "\t")],
        &scrubbed(map),
        &[],
    );
    let (mut t, mut p, mut n) = (String::new(), String::new(), String::new());
    for line in raw.lines() {
        let mut f = line.splitn(3, '\t');
        let (kind, _, value) = (f.next().unwrap_or(""), f.next(), f.next().unwrap_or(""));
        let slot = match kind {
            "T" => &mut t,
            "P" => &mut p,
            "N" => &mut n,
            _ => continue,
        };
        if slot.is_empty() {
            value.clone_into(slot);
        }
    }
    assert_eq!(building(map), Some((t, p, n)));
    assert_eq!(building("### A\nStatus: candidate\n"), None);
}

#[test]
fn gate_commands_match_the_shell() {
    let punch = "# Punch List\n\n## Gates\n\nRun `cargo test -p ns` and `cargo fmt --check`, never `SUCCESS`.\n\
A `<placeholder> x` is a template; `origin/main` is a branch; `bats tests/a.bats` again `cargo test -p ns`.\n\
Unclosed `npm run\n## Items\n- `not a gate here`\n";
    let lib = programs().join("lib/lib.sh");
    let file = std::env::temp_dir().join(format!("ns-gates-{}.md", std::process::id()));
    std::fs::write(&file, punch).expect("the list");
    let script = format!(
        r#". '{}'; PUNCH="$1"; TMPD="$2"; {}; LC_ALL=C sort -u "$TMPD/gates""#,
        lib.display(),
        "eval \"$(sed -n '/^_gate_commands() {/,/^}/p' \"$3\")\"; _gate_commands"
    );
    let tmpd = std::env::temp_dir().join(format!("ns-gates-dir-{}", std::process::id()));
    std::fs::create_dir_all(&tmpd).expect("the folder");
    let out = Command::new("bash")
        .arg("-c")
        .arg(script)
        .arg("bash")
        .arg(&file)
        .arg(&tmpd)
        .arg(programs().join("runtime/morning-receipt.sh"))
        .output()
        .expect("bash runs");
    std::fs::remove_file(&file).expect("the list goes");
    std::fs::remove_dir_all(&tmpd).expect("the folder goes");
    let theirs = String::from_utf8_lossy(&out.stdout).into_owned();
    let ours = gate_commands(punch)
        .iter()
        .fold(String::new(), |o, l| o + l + "\n");
    assert_eq!(ours, theirs);
    assert!(
        theirs.lines().count() >= 3,
        "gates read too little: {theirs:?}"
    );
}
