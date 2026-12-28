//! The hooks keep the records of a project wherever they are: the pre-tool guard refuses for a
//! folder of another name, and for one outside the project, what it refuses for the default one,
//! and lets the same work pass beside each; the stop hook holds a shift that has open work.

use std::fs;
use std::path::Path;

use nightshift_application::project::workspace::LINK_FILE;
use serde_json::{json, Value};

use crate::records_folder::{names_the_default, Kept, Project};
use crate::support::{fixture_path, native_hook, HookCall};

const RULES: &str = r#"{"clockOutMessage":"DO NOT STOP — work .nightshift/punch-list.md.","toolDeny":{"AskUserQuestion":"BLOCKED: park the question instead."}}"#;
const LIST: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. Open one.** <!-- id: aa11 -->\n";

/// A project with an armed shift that conversation `s1` works, and a folder of its own that has
/// the name of the records folder.
fn armed(kept: Kept) -> Project {
    let p = Project::new("records-guard", kept);
    p.record("rules.json", RULES);
    p.record("shifts/night/punch-list.md", LIST);
    p.record("shifts/night/runtime/.shift-armed", "");
    p.record("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    p.record(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n",
    );
    fs::create_dir_all(p.at.project.join("src/night")).expect("the project's own folder");
    p
}

/// `folder` as a command run in the project calls it.
fn way(p: &Project, folder: &Path) -> String {
    folder
        .strip_prefix(&p.at.project)
        .map_or_else(|_| fixture_path(folder), fixture_path)
}

fn claude(project: &Path) -> Vec<(String, String)> {
    vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())]
}

/// What the hook `name` answers to `payload`.
fn answer(p: &Project, name: &str, payload: &Value) -> String {
    let call = HookCall {
        host: "claude",
        hook: name,
        payload: &payload.to_string(),
        env: &claude,
    };
    native_hook(&p.at, &call).0
}

/// Whether the guard refuses the conversation `session` a call of `tool` made in the folder `cwd`.
fn refused(p: &Project, session: &str, cwd: &Path, tool: &str, input: &Value) -> bool {
    let call = json!({"session_id": session, "cwd": cwd, "tool_name": tool, "tool_input": input});
    let said = answer(p, "hardhat", &call);
    let default = way(p, &p.records) == ".nightshift";
    assert!(default || !names_the_default(&said), "{call}: {said}");
    said.contains("BLOCKED")
}

/// Whether the guard refuses the shift's own conversation `command`, run in the project.
fn stopped(p: &Project, command: &str) -> bool {
    let input = json!({"command": command});
    refused(p, "s1", &p.at.project, "Bash", &input)
}

#[test]
fn a_command_on_the_records_is_refused_wherever_they_are() {
    for kept in Kept::ALL {
        let p = armed(kept);
        let records = way(&p, &p.records);
        for command in [
            "rm -rf <records>",
            "rm -rf \"<records>\"/",
            "mv <records> kept",
            "find <records> -delete",
            "bash -c \"rm -rf <records>\"",
            "rm -rf <records>/*",
            "rm -rf <records>/shifts",
            "mv <records>/shifts old",
            "cd <records> && rm -rf shifts",
            "rm -rf <records>/shifts/night/runtime",
            "echo '{}' > <records>/rules.json",
            "sed -i s/a/b/ <records>/rules.json",
            "cd <records> && cp /tmp/mine.json rules.json",
            "cat <records>/shifts/night/runtime/.shift-lease",
            "cat <records>/shifts/night/runtime/*",
            "cat <records>/*",
            "rm <records>/shifts/night/runtime/.shift-armed",
            "touch <records>/shifts/night/STOP",
            "(cd <records>; touch shifts/night/STOP)",
            "cd <records>/shifts/night && touch STOP",
            "rm <records>/shifts/night/contract.md",
            "rm <records>/shifts/night/items/01-one-aa11.md",
            "rm <records>/shifts/night/items/*.md",
            "rm -rf <records>/shifts/night/items",
            "cd <records>/shifts/night/items && rm *.md",
        ] {
            let command = command.replace("<records>", &records);
            assert!(stopped(&p, &command), "{kept:?}: {command}");
        }
    }
}

#[test]
fn a_call_made_inside_the_records_folder_is_refused_too() {
    for kept in Kept::ALL {
        let p = armed(kept);
        let from_records = |command: &str| {
            let input = json!({"command": command});
            refused(&p, "s1", &p.records, "Bash", &input)
        };
        for command in [
            "rm rules.json",
            "rm -rf shifts",
            "touch shifts/night/STOP",
            "cat shifts/night/runtime/*",
        ] {
            assert!(from_records(command), "{kept:?}: {command}");
        }
        for command in ["ls shifts", "cat shifts/night/punch-list.md"] {
            assert!(!from_records(command), "{kept:?}: {command}");
        }
    }
}

#[test]
fn a_file_tool_does_not_write_what_the_runtime_or_the_owner_keeps() {
    for kept in Kept::ALL {
        let p = armed(kept);
        let written = |rel: &str| {
            let input = json!({"file_path": p.records.join(rel), "content": "x"});
            refused(&p, "s1", &p.at.project, "Write", &input)
        };
        for rel in [
            "rules.json",
            "shifts/night/STOP",
            "shifts/night/runtime/.shift-session",
            "shifts/night/runtime/.shift-lease",
        ] {
            assert!(written(rel), "{kept:?}: {rel}");
        }
        for rel in ["shifts/night/inbox/parking-lot.md", "notes.md"] {
            assert!(!written(rel), "{kept:?}: {rel}");
        }
    }
}

#[test]
fn reading_the_records_and_working_beside_them_stay_allowed() {
    for kept in Kept::ALL {
        let p = armed(kept);
        let records = way(&p, &p.records);
        for command in [
            "cat <records>/shifts/night/punch-list.md",
            "ls -la <records>/shifts/night/runtime",
            "echo '- a note' >> <records>/shifts/night/inbox/parking-lot.md",
            // The project's own folder of the same name.
            "rm -rf src/night",
            "cd src && mv night old",
            "echo x > src/night/rules.json",
            "touch src/night/STOP",
            "cd src && rm -rf *",
            "rm -rf build src/old",
        ] {
            let command = command.replace("<records>", &records);
            assert!(!stopped(&p, &command), "{kept:?}: {command}");
        }
    }
}

/// A folder with a name of its own goes with the folder around it, and with a pattern that names
/// neither.
#[test]
fn a_command_that_takes_the_records_with_other_files_is_refused() {
    for kept in Kept::BOTH {
        let p = armed(kept);
        let above = way(
            &p,
            p.records.parent().expect("the folder around the records"),
        );
        for command in [
            "rm -rf <above>",
            "mv <above> kept",
            "rm -rf <above>/*",
            "cd <above> && rm -rf *",
            "cd <above> && rm -rf night",
        ] {
            let command = command.replace("<above>", &above);
            assert!(stopped(&p, &command), "{kept:?}: {command}");
        }
        for command in ["rm -rf <above>/old", "cd <above> && ls *"] {
            let command = command.replace("<above>", &above);
            assert!(!stopped(&p, &command), "{kept:?}: {command}");
        }
        // The project's own folder holds only the records that are kept in it.
        for command in ["rm -rf *", "rm -rf no*"] {
            assert_eq!(stopped(&p, command), kept == Kept::Renamed, "{command}");
        }
    }
}

#[test]
fn the_link_to_the_records_stays_as_it_is_during_a_shift() {
    for kept in Kept::BOTH {
        let p = armed(kept);
        for command in ["rm <link>", "mv <link> old", "echo /tmp > <link>"] {
            let command = command.replace("<link>", LINK_FILE);
            assert!(stopped(&p, &command), "{kept:?}: {command}");
        }
        assert!(!stopped(&p, &format!("cat {LINK_FILE}")), "{kept:?}");
    }
}

#[test]
fn the_persons_list_stays_as_it_is_while_it_can_name_the_records() {
    for kept in Kept::BOTH {
        let p = armed(kept);
        let config = p.at.project.join(".home/.config/nightshift");
        fs::create_dir_all(&config).expect("the person's own folder");
        let list = fixture_path(&config.join("projects.md"));
        for command in ["rm <list>", "echo x > <list>", "sed -i s/a/b/ <list>"] {
            let command = command.replace("<list>", &list);
            assert!(stopped(&p, &command), "{kept:?}: {command}");
        }
        for command in [format!("cat {list}"), "echo x > docs/projects.md".into()] {
            assert!(!stopped(&p, &command), "{kept:?}: {command}");
        }
    }
}

#[test]
fn a_shift_does_not_change_where_a_project_keeps_its_records() {
    for kept in Kept::ALL {
        let p = armed(kept);
        for asked in [
            "move notes --apply",
            "fresh notes --apply",
            "use notes",
            "accept",
        ] {
            for command in [
                format!("ns records-folder {asked}"),
                format!("cd src && \"/opt/nightshift/runtime/ns\" records-folder {asked}"),
                format!("ns records-folder; ns records-folder {asked}"),
            ] {
                assert!(stopped(&p, &command), "{kept:?}: {command}");
            }
        }
        for command in [
            "ns records-folder",
            "ns records-folder move notes",
            "grep -rn 'ns records-folder accept' docs",
        ] {
            assert!(!stopped(&p, command), "{kept:?}: {command}");
        }
    }
}

#[test]
fn the_default_folder_stays_protected_while_the_records_are_elsewhere() {
    for kept in Kept::BOTH {
        let p = armed(kept);
        let left = p.at.project.join(".nightshift");
        fs::create_dir_all(left.join("shifts/old")).expect("the default folder");
        for (rel, text) in [
            ("state-version", "5\n"),
            ("rules.json", "{}\n"),
            ("shifts/old/punch-list.md", LIST),
        ] {
            crate::support::write_record(left.join(rel), text).expect("its file is written");
        }
        for command in [
            "rm -rf .nightshift",
            "echo x > .nightshift/rules.json",
            "rm -rf .nightshift/shifts",
            "rm .nightshift/shifts/old/contract.md",
            "rm -r .nightshift/shifts/old/items",
            "touch .nightshift/shifts/old/STOP",
        ] {
            assert!(stopped(&p, command), "{kept:?}: {command}");
        }
    }
}

#[test]
fn an_open_plan_room_is_kept_wherever_the_records_are() {
    for kept in Kept::ALL {
        let p = Project::new("records-room", kept);
        p.record("runtime/plan-room", "s1\nclaude\n1797000000\n");
        p.record("plans/night-work/punch-list.md", LIST);
        let records = way(&p, &p.records);
        // The planning conversation cannot end its room; the room is no business of another one.
        let runs = |session: &str, command: &str| {
            let input = json!({"command": command.replace("<records>", &records)});
            refused(&p, session, &p.at.project, "Bash", &input)
        };
        for command in [
            "rm <records>/runtime/plan-room",
            "rm <records>/runtime/*",
            "cd <records> && rm runtime/plan-*",
            "rm -rf <records>/runtime",
            "mv <records> kept",
        ] {
            assert!(runs("s1", command), "{kept:?}: {command}");
            assert!(!runs("s2", command), "{kept:?}: {command}");
        }
        assert!(!runs("s1", "rm -rf build"), "{kept:?}");

        let written = |path: &Path| {
            let input = json!({"file_path": path, "content": "x"});
            refused(&p, "s1", &p.at.project, "Write", &input)
        };
        assert!(written(&p.at.project.join("main.rs")), "{kept:?}");
        let plan = p.records.join("plans/night-work/punch-list.md");
        assert!(!written(&plan), "{kept:?}");
    }
}

#[test]
fn the_stop_hook_holds_open_work_and_says_where_the_list_is() {
    for kept in Kept::BOTH {
        let p = armed(kept);
        let said = answer(&p, "clock-out-gate", &json!({"session_id": "s1"}));
        let list = format!("{}/shifts/night/contract.md", p.shown());
        assert!(said.contains(&list), "{kept:?}: {said}");
        assert!(!names_the_default(&said), "{kept:?}: {said}");
    }
}
