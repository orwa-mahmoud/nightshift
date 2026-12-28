//! Usage readings land in the segment table as the shell records them, and the totals, hosts,
//! host totals, marks and the active item read back the same. A new segment's epoch suffix is
//! compared as a placeholder.

use crate::support::{lib_shell_on, Fixture};
use nightshift_application::host::usage;
use nightshift_application::project::site::Site;
use nightshift_domain::usage::{span_hosts, Reading};
use regex::Regex;

fn file(site: &Fixture, name: &str) -> String {
    let text = crate::support::read_record(
        site.project
            .join(".nightshift/shifts/night/runtime/usage")
            .join(name),
    )
    .unwrap_or_default();
    Regex::new(r"#[0-9]+")
        .expect("compiles")
        .replace_all(&text, "#<now>")
        .into_owned()
}

/// host, model, source, identity, offset, fields, carry
const READINGS: [[&str; 7]; 9] = [
    [
        "codex",
        "gpt-5",
        "rollout",
        "a.jsonl",
        "",
        "input=100,output=10",
        "",
    ],
    [
        "codex",
        "gpt-5",
        "rollout",
        "a.jsonl",
        "",
        "input=150,output=30,reasoning=5",
        "",
    ],
    [
        "codex",
        "",
        "rollout",
        "a.jsonl",
        "",
        "input=20,output=2",
        "",
    ],
    [
        "codex",
        "",
        "rollout",
        "a.jsonl",
        "",
        "input=40,output=9",
        "",
    ],
    [
        "claude",
        "opus",
        "transcript-incremental",
        "/t/s.jsonl",
        "120",
        "input=5,cache_read=50,output=7",
        "req1",
    ],
    [
        "claude",
        "",
        "transcript-incremental",
        "/t/s.jsonl",
        "300",
        "input=3,cache_write=9,output=1",
        "req2",
    ],
    [
        "cursor",
        "grok",
        "stop-payload",
        "cursor:c1",
        "",
        "input=70,output=4",
        "",
    ],
    [
        "cursor",
        "grok",
        "stop-payload",
        "cursor:c1",
        "",
        "input=30,output=2",
        "",
    ],
    [
        "codex",
        "gpt-5",
        "rollout",
        "b.jsonl",
        "",
        "cache_write=1",
        "",
    ],
];

#[test]
fn usage_records_match_the_shell() {
    let shell_site = Fixture::new("usage-shell");
    let native_site = Fixture::new("usage-native");
    for site in [&shell_site, &native_site] {
        site.file("state-version", "5\n");
        site.file("shifts/night/punch-list.md", "# Punch List — night\n");
        site.file("shifts/night/runtime/shift-log.md", "");
    }
    std::env::set_var("NIGHTSHIFT_SHIFT", "night");
    let native =
        Site::open(&native_site.project, Some("night".to_owned())).expect("the site opens");
    let mut earlier = String::new();
    for r in READINGS {
        earlier = one_reading(&shell_site, &native_site, &native, r, &earlier);
    }
    marks_and_active(&shell_site, &native_site, &native);
}

/// Record one reading on both sites and compare everything read back; the host totals after it.
fn one_reading(
    shell_site: &Fixture,
    native_site: &Fixture,
    native: &Site,
    r: [&str; 7],
    earlier: &str,
) -> String {
    lib_shell_on(shell_site, "ns_usage_record \"$@\"", &r);
    let reading = Reading {
        host: r[0],
        model: r[1],
        source: r[2],
        id: r[3],
        offset: r[4],
        fields: r[5],
        carry: r[6],
    };
    usage::record(native, &reading).expect("the reading is recorded");
    assert_eq!(
        file(native_site, "segments.tsv"),
        file(shell_site, "segments.tsv"),
        "the table after {r:?}"
    );
    assert_eq!(
        usage::total(native).unwrap_or_default(),
        lib_shell_on(shell_site, "ns_usage_total \"$1\"", &[]),
        "the total after {r:?}"
    );
    assert_eq!(
        usage::segments(native).to_string(),
        lib_shell_on(shell_site, "ns_usage_segments \"$1\"", &[]).trim_end()
    );
    assert_eq!(
        usage::hosts(native).unwrap_or_default(),
        lib_shell_on(shell_site, "ns_usage_hosts \"$1\"", &[])
    );
    let later = usage::host_totals(native).unwrap_or_default();
    assert_eq!(
        later,
        lib_shell_on(shell_site, "ns_usage_host_totals \"$1\"", &[]),
        "the host totals after {r:?}"
    );
    let expected = lib_shell_on(
        shell_site,
        "ns_usage_span_hosts \"$2\" \"$3\"",
        &[earlier, later.as_str()],
    );
    assert_eq!(
        span_hosts(earlier, &later),
        expected,
        "the hosts that moved after {r:?}"
    );
    later
}

fn marks_and_active(shell_site: &Fixture, native_site: &Fixture, native: &Site) {
    for (label, kind, at) in [
        ("arm", "arm", "100"),
        ("1. First", "tick", "200"),
        ("2. Second", "switch", ""),
    ] {
        lib_shell_on(shell_site, "ns_usage_mark \"$@\"", &[label, kind, at]);
        usage::mark(native, label, kind, at.parse().ok(), None, None).expect("the mark is written");
    }
    let marks = |site: &Fixture| {
        let text = file(site, "marks.tsv");
        text.lines()
            .map(|l| l.split_once('\t').map_or(l, |(_, rest)| rest).to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(marks(native_site), marks(shell_site));
    assert_eq!(
        usage::mark_count(native).to_string(),
        lib_shell_on(shell_site, "ns_usage_mark_count \"$1\"", &[]).trim_end()
    );
    for label in [Some("3. Third"), None] {
        lib_shell_on(
            shell_site,
            "ns_usage_set_active \"$@\"",
            &[label.unwrap_or("")],
        );
        usage::set_active(native, label).expect("the active item is set");
        assert_eq!(
            usage::active(native).unwrap_or_default(),
            lib_shell_on(shell_site, "ns_usage_active \"$1\"", &[])
        );
    }
}

/// Earlier readings cannot be taken again, so a table with a damaged byte is left whole.
#[test]
fn a_damaged_table_keeps_the_readings_it_holds() {
    let site = Fixture::new("usage-damaged-table");
    site.file("state-version", "5\n");
    let native = Site::open(&site.project, Some("night".into())).expect("the site opens");
    let reading = |id| Reading {
        host: "codex",
        model: "gpt-5",
        source: "rollout",
        id,
        offset: "",
        fields: "input=100,output=10",
        carry: "",
    };
    usage::record(&native, &reading("a.jsonl")).expect("the first reading is kept");
    let table = site
        .project
        .join(".nightshift/shifts/night/runtime/usage/segments.tsv");
    let mut held = std::fs::read(&table).expect("the table");
    held.extend(b"caf\xe9\n");
    crate::support::write_record(&table, &held).expect("the damaged table");
    assert!(usage::record(&native, &reading("b.jsonl")).is_err());
    assert!(usage::hand_over(&native, "a.jsonl").is_err());
    assert_eq!(std::fs::read(&table).expect("the table"), held);
}
