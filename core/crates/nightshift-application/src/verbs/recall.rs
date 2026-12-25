//! `ns recall`: one short excerpt of this shift's earlier session, on demand. It looks only in the
//! sessions the shift's own records name, only where this computer still keeps them, and writes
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

/// `text` in small letters, each character still one, so a place in it is the same place in `text`.
fn lowered(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().map(|c| c.to_lowercase().next().unwrap_or(c))
}

/// What was said around the first place `text` holds `find`, without regard to case, `around`
/// characters on each side.
fn excerpt(text: &str, find: &str, around: usize) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let lower: Vec<char> = lowered(text).collect();
    let wanted: Vec<char> = lowered(find).collect();
    if wanted.is_empty() {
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
    Some(nightshift_domain::line_ends::one_line(&out))
}

/// The sessions the shift's own records name: the one that owns the shift, and every one that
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

/// `ns recall [--project DIR] [--shift NAME] --find TEXT [--max N]`.
pub fn run(args: &[String]) -> u8 {
    let asked = match parse(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    if asked.find.trim().is_empty() {
        return usage("--find is required");
    }
    let workspace = match workspace_root(&asked.project) {
        Ok(root) => root,
        Err(e) => return usage(&e.to_string()),
    };
    let named = (!asked.run.is_empty())
        .then_some(asked.run.clone())
        .or_else(super::named_shift);
    let site = match Site::choose(&workspace, named) {
        Ok(site) => site,
        Err(e) => return usage(&e),
    };
    match search(&site, &asked) {
        None => println!("unavailable: this computer keeps no earlier session of this shift; carry on from the shift's records"),
        Some(0) => println!("nothing found: the shift's earlier session on this computer does not mention it"),
        Some(_) => {}
    }
    0
}

/// What `ns recall` is asked: where to look, what to find, and how much of it to show.
struct Asked {
    project: PathBuf,
    run: String,
    find: String,
    max: usize,
    around: usize,
}

/// What the arguments ask; the exit status when they ask for the usage or are not ones the verb
/// takes.
fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: super::host_project(),
        run: String::new(),
        find: String::new(),
        max: DEFAULT_MAX,
        around: DEFAULT_AROUND,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if matches!(arg, "-h" | "--help") {
            print!("{USAGE}");
            return Err(2);
        }
        let Some(value) = args.get(i + 1) else {
            return Err(usage(&format!("{arg} needs a value")));
        };
        match arg {
            "--project" => asked.project = value.into(),
            "--shift" => value.clone_into(&mut asked.run),
            "--find" => value.clone_into(&mut asked.find),
            "--max" => match value.parse::<usize>() {
                Ok(n) if n > 0 => asked.max = n,
                _ => return Err(usage("--max counts from 1")),
            },
            "--around" => match value.parse::<usize>() {
                Ok(n) => asked.around = n,
                Err(_) => return Err(usage("--around is a whole number of characters")),
            },
            other => return Err(usage(&format!("unknown argument: {other}"))),
        }
        i += 2;
    }
    Ok(asked)
}

/// Prints the excerpts of the shift's earlier sessions that mention what is asked, up to the
/// most asked for. Answers how many were shown, or `None` when no earlier session is kept.
fn search(site: &Site, asked: &Asked) -> Option<usize> {
    let mut shown = 0;
    let mut kept_here = false;
    // A session may be on record by its id and by its label: its transcript is read once.
    let transcripts: BTreeSet<PathBuf> = sessions(site)
        .iter()
        .filter_map(|session| nightshift_infra::observed::transcript_of(session))
        .filter(|t| nightshift_infra::state_dir::is_plain_file(t))
        .collect();
    for transcript in transcripts {
        kept_here = true;
        let read = nightshift_infra::growing_file::first_to_last(&transcript, |lines| {
            for piece in mentions(lines, asked).take(asked.max - shown) {
                shown += 1;
                println!("excerpt {shown}: {piece}");
            }
        });
        if let Err(e) = read {
            eprintln!("{} cannot be read: {e}", transcript.display());
        }
        if shown >= asked.max {
            return Some(shown);
        }
    }
    kept_here.then_some(shown)
}

/// The excerpts of a transcript's lines that mention what is asked, in the order they were said.
fn mentions<'a>(
    lines: impl Iterator<Item = String> + 'a,
    asked: &'a Asked,
) -> impl Iterator<Item = String> + 'a {
    let find: String = lowered(&asked.find).collect();
    // A transcript's line is JSON, which writes a quote or a backslash with another in front.
    let written = Value::from(find.as_str()).to_string();
    let written = written[1..written.len() - 1].to_owned();
    lines
        .filter(move |l| {
            let line: String = lowered(l).collect();
            line.contains(&find) || line.contains(&written)
        })
        .flat_map(|line| {
            let mut said = Vec::new();
            match serde_json::from_str::<Value>(&line) {
                Ok(value) => texts(&value, &mut said),
                Err(_) => said.push(line),
            }
            said.into_iter()
                .filter_map(|s| excerpt(&s, &asked.find, asked.around))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn quoted_words_a_windows_path_and_a_text_in_turkish_are_found() {
        let said = r#"İşlem: keep "Night Mode" in C:\work\app"#;
        let transcript = serde_json::json!({ "message": { "content": said } }).to_string();
        for find in [r#""night mode""#, r"c:\work\app", "işlem"] {
            let asked = Asked {
                project: PathBuf::new(),
                run: String::new(),
                find: find.to_owned(),
                max: DEFAULT_MAX,
                around: DEFAULT_AROUND,
            };
            let found: Vec<String> = mentions([transcript.clone()].into_iter(), &asked).collect();
            assert_eq!(found, [said], "{find}");
        }
    }
}
