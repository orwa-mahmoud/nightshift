//! A receipt's usage section, and the formatters it is built from, read as the shell writes them:
//! every real item ledger on the developer's laptop, and session lines made to cover shared and
//! legacy Cursor turns, handoffs, a budget's events and an agent's blank zeros.

use std::path::PathBuf;

use crate::support::lib_shell;
use nightshift_application::host::hosts;
use nightshift_application::system::clock::{local_time, Precision};
use nightshift_domain::budget;
use nightshift_domain::session_words as words;
use nightshift_domain::usage_section::{section, Context};

fn native(data: &str) -> String {
    let lt = |e: &str| {
        (!e.is_empty() && e.bytes().all(|b| b.is_ascii_digit()))
            .then(|| {
                e.parse()
                    .ok()
                    .and_then(|n| local_time(n, Precision::Minute))
            })
            .flatten()
    };
    let overlap = |host: &str| {
        hosts::field(host, "USAGE_OVERLAP")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                "Overlap between the dimensions is unknown for this host.".to_owned()
            })
    };
    section(
        data,
        &Context {
            local_time: &lt,
            overlap: &overlap,
        },
    )
}

fn ledgers() -> Vec<PathBuf> {
    crate::support::files_under(&crate::support::sample_states(), &|p| {
        p.to_string_lossy().ends_with(".md.tsv")
            && p.components()
                .any(|c| c.as_os_str().to_string_lossy().contains(".nightshift"))
    })
}

const MADE: [&str; 4] = [
    "s-1111aaaa 1797000000 1797003600 3000 1200 300 switched-away cw=40 cr=5000 rea=- paused=600 why=usage%20limit host=claude/opus effort=high commits=abc1234,def5678 note=half%20way limit=soft%2030m hard=1797003000\n\
     s-2222bbbb 1797004000 1797005000 900 - - ticked cw=- cr=- rea=- paused=0 host=cursor/grok-4.7 effort=xhigh turn=t1/input=500,output=20/P02;P03 turn=t2/input=70,output=3/P02 soft=1797004500\n\
     - - - off off off stopped cw=off cr=off rea=off paused=off hard=1797006000",
    "s-3 1797000000 1797000600 600 0 0 ticked cw=0 cr=0 rea=0 paused=0 host=claude/- run=night\n\
     s-4 1797000600 1797001200 500 800 40 ticked cw=- cr=- rea=- paused=0 host=claude/opus run=night-helper-x",
    "s-5 1797000000 1797000600 600 - - ticked cw=- cr=- rea=- paused=- host=cursor/grok turn=input=90,output=9 with=P04;%20P05",
    "- - - off off off ticked cw=off cr=off rea=off paused=off",
];

#[test]
fn usage_sections_match_the_shell() {
    // The times are written in this process, in the zone the fixtures were recorded in.
    crate::support::git_identity();
    let mut cases: Vec<String> = MADE
        .iter()
        .map(|s| {
            s.lines()
                .map(str::trim_start)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect();
    // Forty ledgers cover every shape the laptop holds; the shell takes a second or so for each.
    for ledger in ledgers().into_iter().take(40) {
        cases.push(
            std::fs::read_to_string(&ledger)
                .unwrap_or_default()
                .trim_end_matches('\n')
                .to_owned(),
        );
    }
    for data in cases {
        assert_eq!(
            native(&data),
            lib_shell("ns_receipt_usage_section \"$1\"", &[&data]),
            "{data}"
        );
    }
}

/// The shift's own zeros beside its agent's work are blank, whether the record names the agent's
/// role in the current word or in layout 3's.
#[test]
fn a_shifts_zeros_beside_its_agents_work_are_blank_under_either_role_word() {
    crate::support::git_identity();
    // The section under the name `run=` gives the agent, written back as the record first had it.
    let named = |name: &str| {
        native(&MADE[1].replace("night-helper-x", name)).replace(name, "night-helper-x")
    };
    assert_eq!(named("night-builder-x"), named("night-helper-x"));
    assert_ne!(
        named("night-builder-x"),
        named("night-other-x"),
        "only an agent's work blanks them"
    );
}

#[test]
fn formatters_match_the_shell() {
    for n in [
        "0",
        "999",
        "1000",
        "1949",
        "1950",
        "999949",
        "999950",
        "1000000",
        "123456789",
        "999950000",
        "4200000000000",
        "x7",
    ] {
        assert_eq!(
            words::scale(n),
            lib_shell("ns_usage_scale \"$1\"", &[n]),
            "scale {n}"
        );
    }
    for s in ["", "0", "59", "60", "3599", "3600", "86399", "off"] {
        assert_eq!(
            words::duration(s),
            lib_shell("ns_usage_duration \"$1\"", &[s]),
            "duration {s}"
        );
    }
    for t in ["3h 20m 5s", "45m", "1.5h 2s", "12", "2s 3m"] {
        assert_eq!(
            words::parse_seconds(t).to_string(),
            lib_shell("ns_usage_parse_seconds \"$1\"", &[t]),
            "seconds {t}"
        );
    }
    for (hosts, effort) in [
        ("claude/opus", "high"),
        ("claude/-+codex/gpt-5.5", ""),
        ("cursor", "xhigh"),
        ("+", "x"),
    ] {
        let line = format!("{hosts}\t{effort}\n");
        assert_eq!(
            words::ran_words(&line),
            lib_shell("ns_session_ran_words \"$1\" \"$2\"", &[hosts, effort]),
            "ran {hosts}"
        );
        assert_eq!(
            words::host_words(hosts),
            lib_shell("ns_session_host_words \"$1\"", &[hosts]),
            "hosts {hosts}"
        );
    }
    for f in ["input=1200,output=30000", "cache_read=7", ""] {
        assert_eq!(
            words::turn_words(f),
            lib_shell("ns_receipt_turn_words \"$1\"", &[f]),
            "turn {f}"
        );
    }
    let odd = "a b\tc%d";
    assert_eq!(
        words::encode(odd),
        lib_shell("ns_receipt_encode \"$1\"", &[odd])
    );
    assert_eq!(words::decode(&words::encode(odd)), odd);
    let line = "s 1 2 3 4 5 ticked host=x/y turn=a turn=b why=w%20x";
    assert_eq!(
        words::extra(line, "why"),
        lib_shell("ns_session_extra \"$1\" why", &[line]).trim_end()
    );
    assert_eq!(
        words::turns(line).join("\n"),
        lib_shell("ns_session_turns \"$1\"", &[line]).trim_end()
    );
    for text in [
        "soft 30m, hard 2M",
        "hard 4.35k",
        "soft 1h 2M",
        "soft 0.0001k",
        "hard 3x",
        "",
    ] {
        let ours = budget::parse(text).map_or_default(|b| b.line());
        assert_eq!(
            ours,
            lib_shell("ns_budget_parse \"$1\"", &[text]).trim_end(),
            "budget {text:?}"
        );
    }
}
