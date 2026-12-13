//! `ns recall`: one short excerpt of this run's earlier session, on demand. It looks only in the
//! sessions the run's own records name, only where this computer still keeps them, and writes
//! nothing: where a session's transcript lives is the person's own, and what it holds never
//! becomes part of a record. Exit 0 found or not, 2 usage.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use serde_json::Value;

const USAGE: &str = include_str!("../../usage/recall.txt");
const DEFAULT_MAX: usize = 3;
/// How much of what was said is shown on each side of the words asked for when `--around` names
/// none, in characters.
const DEFAULT_AROUND: usize = 300;

fn usage(message: &str) -> u8 {
    eprintln!("recall: {message}");
    2
}

/// Every piece of text a transcript line holds, wherever its host keeps it.
fn texts(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => out.push(s.clone()),
        Value::Array(items) => items.iter().for_each(|v| texts(v, out)),
        Value::Object(fields) => fields
            .iter()
            .filter(|(key, _)| {
                matches!(
                    key.as_str(),
                    "text" | "content" | "message" | "thinking" | "result" | "output"
                )
            })
            .for_each(|(_, v)| texts(v, out)),
        _ => {}
    }
}

/// What was said around the first place `text` holds `find`, without regard to case, `around`
/// characters on each side.
fn excerpt(text: &str, find: &str, around: usize) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    let wanted: Vec<char> = find.to_lowercase().chars().collect();
    if wanted.is_empty() || lower.len() != chars.len() {
        return None;
    }
    let at = lower
        .windows(wanted.len())
        .position(|w| w == wanted.as_slice())?;
    let from = at.saturating_sub(around);
    let to = (at + wanted.len() + around).min(chars.len());
    let mut out: String = chars[from..to].iter().collect();
    if from > 0 {
        out.insert(0, '…');
    }
    if to < chars.len() {
        out.push('…');
    }
    Some(out.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The sessions the run's own records name: the one that owns the shift, and every one that
/// wrote to its event streams.
fn sessions(site: &Site) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = nightshift_infra::events::read(site)
        .events
        .into_iter()
        .map(|e| e.worker)
        .collect();
    if let Some(owner) = site
        .path("session")
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|t| t.lines().next().map(str::to_owned))
    {
        found.insert(owner);
    }
    found.retain(|s| !s.is_empty());
    found
}

/// `ns recall [--project DIR] [--run NAME] --find TEXT [--max N]`.
pub fn run(args: &[String]) -> u8 {
    let mut project: PathBuf = super::host_project();
    let (mut run, mut find, mut max) = (String::new(), String::new(), DEFAULT_MAX);
    let mut around = DEFAULT_AROUND;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if matches!(arg, "-h" | "--help") {
            print!("{USAGE}");
            return 2;
        }
        let Some(value) = args.get(i + 1) else {
            return usage(&format!("{arg} needs a value"));
        };
        match arg {
            "--project" => project = value.into(),
            "--run" => value.clone_into(&mut run),
            "--find" => value.clone_into(&mut find),
            "--max" => match value.parse::<usize>() {
                Ok(n) if n > 0 => max = n,
                _ => return usage("--max counts from 1"),
            },
            "--around" => match value.parse::<usize>() {
                Ok(n) => around = n,
                Err(_) => return usage("--around is a whole number of characters"),
            },
            other => return usage(&format!("unknown argument: {other}")),
        }
        i += 2;
    }
    if find.trim().is_empty() {
        return usage("--find is required");
    }
    let Ok(workspace) = workspace_root(&project) else {
        return usage(&format!("no workspace at {}", project.display()));
    };
    let named = (!run.is_empty()).then_some(run).or_else(super::named_run);
    let site = match Site::choose(&workspace, named) {
        Ok(site) => site,
        Err(e) => return usage(&e),
    };
    let mut shown = 0;
    let mut kept_here = false;
    'sessions: for session in sessions(&site) {
        let Some(transcript) = nightshift_infra::observed::transcript_of(&session)
            .filter(|t| nightshift_infra::state_dir::is_plain_file(t))
        else {
            continue;
        };
        kept_here = true;
        let Ok(text) = fs::read_to_string(&transcript) else {
            continue;
        };
        for line in text
            .lines()
            .filter(|l| l.to_lowercase().contains(&find.to_lowercase()))
        {
            let mut said = Vec::new();
            match serde_json::from_str::<Value>(line) {
                Ok(value) => texts(&value, &mut said),
                Err(_) => said.push(line.to_owned()),
            }
            for piece in said.iter().filter_map(|s| excerpt(s, &find, around)) {
                shown += 1;
                println!("excerpt {shown}: {piece}");
                if shown >= max {
                    break 'sessions;
                }
            }
        }
    }
    if !kept_here {
        println!("unavailable: this computer keeps no earlier session of this run; carry on from the run's records");
    } else if shown == 0 {
        println!("nothing found: the run's earlier session on this computer does not mention it");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::excerpt;

    #[test]
    fn an_excerpt_shows_as_much_around_the_words_as_asked() {
        let said = format!("{}the deploy key moved{}", "a".repeat(500), "b".repeat(500));
        let narrow = excerpt(&said, "DEPLOY KEY", 5).expect("found");
        // Five characters each side of the match: "athe " before it, " move" after.
        assert_eq!(narrow, "…athe deploy key move…");
        let wide = excerpt(&said, "deploy key", 2_000).expect("found");
        assert_eq!(wide, said, "a context wider than the text shows all of it");
        assert_eq!(excerpt(&said, "missing", 300), None);
    }
}
