//! `ns apply-profile` previews and applies the shipped profiles as the shell does: the list, every
//! profile in fill and replace mode over owner rules, a version-2 profile's shift block and Gates
//! written, an older defaults file, no rules file, and the refusals.

use std::path::Path;

use crate::support::{compare_writes_env, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn plugin(_: &Path) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    vec![(
        "NIGHTSHIFT_PLUGIN_ROOT".to_owned(),
        std::fs::canonicalize(root)
            .expect("the plugin")
            .display()
            .to_string(),
    )]
}

fn same(t: &str) -> String {
    t.to_owned()
}

fn site(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file(
        "rules.json",
        &TEMPLATE
            .replacen("\"watchMinutes\": 10", "\"watchMinutes\": 25", 1)
            .replacen("\"shift\": {", "\"shift\": {\n    \"hours\": 6,", 1),
    );
    f.file(
        "runs/night/punch-list.md",
        "# Punch List — night\n\n## Shift contract\n\n- Work.\n\n## Gates\n\nold gates\n\n## Items\n\n- [ ] **1. One.**\n",
    );
}

fn case(name: &str, build: &dyn Fn(&Fixture), rest: Vec<String>) {
    compare_writes_env(
        "apply-profile",
        name,
        Some("night"),
        build,
        move |p| {
            let mut v = vec!["--project".to_owned(), p.display().to_string()];
            v.extend(rest.iter().cloned());
            v
        },
        &plugin,
        &same,
    );
}

fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn apply_profile_answers_as_the_shell_does() {
    case("ap-list", &site, words(&["--list"]));
    let profiles = [
        "balanced",
        "fast",
        "isolated-branch",
        "no-push",
        "strict-secrets",
        "strict",
    ];
    for p in profiles {
        for mode in ["fill", "replace"] {
            case(
                &format!("ap-{p}-{mode}"),
                &site,
                words(&["--profile", p, "--mode", mode]),
            );
        }
        case(
            &format!("ap-{p}-apply"),
            &site,
            words(&["--profile", p, "--mode", "replace", "--apply"]),
        );
    }
    let bare = |f: &Fixture| {
        f.file("state-version", "3\n");
        f.file("runs/night/punch-list.md", "## Items\n");
        f.file("run/shift-defaults.json", "{\"schemaVersion\":1,\"verificationProfile\":\"strict\",\"hours\":4,\"toolingPolicy\":\"existing-tools\",\"execution\":\"review-first\"}\n");
    };
    for p in profiles {
        case(
            &format!("ap-{p}-bare"),
            &bare,
            words(&["--profile", p, "--mode", "fill"]),
        );
    }
    let armed = |f: &Fixture| {
        site(f);
        f.file("runs/night/run/.shift-armed", "");
    };
    case(
        "ap-armed",
        &armed,
        words(&["--profile", "strict", "--mode", "replace", "--apply"]),
    );
    let no_gates = |f: &Fixture| {
        site(f);
        f.file("runs/night/punch-list.md", "## Items\n");
    };
    for p in profiles {
        case(
            &format!("ap-{p}-no-gates"),
            &no_gates,
            words(&["--profile", p, "--mode", "replace", "--apply"]),
        );
    }
    for (name, rest) in [
        (
            "ap-unknown",
            words(&["--profile", "nope", "--mode", "fill"]),
        ),
        (
            "ap-bad-name",
            words(&["--profile", "../x", "--mode", "fill"]),
        ),
        (
            "ap-bad-mode",
            words(&["--profile", "strict", "--mode", "merge"]),
        ),
        ("ap-bogus", words(&["--bogus"])),
        ("ap-help", words(&["--help"])),
        ("ap-no-value", words(&["--mode"])),
    ] {
        case(name, &site, rest);
    }
    case(
        "ap-no-state",
        &|f: &Fixture| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
        words(&["--profile", "strict", "--mode", "fill"]),
    );
}
