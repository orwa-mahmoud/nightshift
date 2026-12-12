//! Pauses, resumes and usage-limit notes are recorded as the shell records them, and the gaps
//! inside a span, by total and by reason, the last pause, the generation and the last item's span
//! read back the same.

use std::path::Path;
use std::process::Command;

use crate::support::Fixture;
use nightshift_infra::site::Site;
use nightshift_infra::usage;

fn shell(site: &Fixture, call: &str, args: &[&str]) -> String {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; {call}", lib.display()))
            .arg("bash")
            .arg(site.project.join(".nightshift"))
            .args(args)
            .env("NIGHTSHIFT_RUN", "night");
        crate::recorded::shell(&mut command, None)
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn read(site: &Fixture, name: &str) -> String {
    std::fs::read_to_string(
        site.project
            .join(".nightshift/runs/night/run/usage")
            .join(name),
    )
    .unwrap_or_default()
}

/// The same records written on both sites, through each side's own writers.
fn record(shell_site: &Fixture, native: &Site) {
    for (reason, at) in [("revival", "1000"), ("stop", "1500"), ("", "2600")] {
        shell(shell_site, "ns_usage_pause \"$@\"", &[reason, at]);
        usage::pause(native, reason, at.parse().ok()).expect("the pause is written");
    }
    for at in ["1200", "1200", "2000"] {
        shell(shell_site, "ns_usage_resume \"$@\"", &[at]);
        usage::resume(native, at.parse().ok()).expect("the resume is written");
    }
    for (failed, next) in [
        ("3000", "3400"),
        ("3100", "3400"),
        ("3000", "3400"),
        ("4000", ""),
        ("4500", "4400"),
    ] {
        shell(
            shell_site,
            "_ns_usage_note_limit_pause \"$@\"",
            &[failed, next],
        );
        usage::note_limit_pause(native, failed.parse().unwrap_or(0), next.parse().ok())
            .expect("the limit pause is written");
    }
}

#[test]
fn pauses_match_the_shell() {
    let shell_site = Fixture::new("pauses-shell");
    let native_site = Fixture::new("pauses-native");
    let marks = "900\tarm\t\t\t\tgen-1\n1100\t1. One\tinput=10\ttick\t\n2500\t2. Two\tinput=40,output=3\ttick\t\n3500\t3. Three\tinput=90,output=8\tswitch\t\n";
    for site in [&shell_site, &native_site] {
        site.file("state-version", "3\n");
        site.file("runs/night/punch-list.md", "# Punch List — night\n");
        site.file("runs/night/run/usage/marks.tsv", marks);
        site.file("runs/night/run/usage/pauses.tsv", "1300\t\n1300\tdouble\n");
    }
    std::env::set_var("NIGHTSHIFT_RUN", "night");
    let native =
        Site::open(&native_site.project, Some("night".to_owned())).expect("the site opens");
    record(&shell_site, &native);
    for name in ["pauses.tsv", "resumes.tsv", "pause-open"] {
        assert_eq!(read(&native_site, name), read(&shell_site, name), "{name}");
    }
    for (from, to) in [
        (0, 9999),
        (900, 1400),
        (1400, 2700),
        (2900, 3500),
        (3000, 3001),
        (4000, 9999),
    ] {
        let (f, t) = (from.to_string(), to.to_string());
        assert_eq!(
            usage::paused_between(&native, from, to).unwrap_or_default(),
            shell(
                &shell_site,
                "ns_usage_paused_between \"$1\" \"$2\" \"$3\"",
                &[&f, &t]
            ),
            "between {from} and {to}"
        );
        assert_eq!(
            usage::pauses_by_reason(&native, from, to).unwrap_or_default(),
            shell(
                &shell_site,
                "ns_usage_pauses_by_reason \"$1\" \"$2\" \"$3\"",
                &[&f, &t]
            ),
            "by reason between {from} and {to}"
        );
    }
    assert_eq!(
        usage::last_pause(&native)
            .map(|p| p.to_string() + "\n")
            .unwrap_or_default(),
        shell(&shell_site, "ns_usage_last_pause \"$1\"", &[])
    );
    assert_eq!(
        usage::generation(&native, None),
        shell(&shell_site, "ns_usage_generation \"$1\"", &[])
    );
    assert_eq!(
        usage::last_item(&native).unwrap_or_default(),
        shell(&shell_site, "ns_usage_last_item \"$1\"", &[])
    );
}
