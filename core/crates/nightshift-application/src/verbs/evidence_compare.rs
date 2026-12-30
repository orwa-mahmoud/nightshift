//! `ns evidence-compare`: score one baseline against the findings ledger as it stands now.

use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::project::site::Site;
use crate::receipt::evidence_compare::run as compare;

const USAGE: &str = "usage: ns evidence-compare --project DIR --baseline ID [--json|--md]";

fn usage() -> u8 {
    eprintln!("{USAGE}");
    1
}

fn die(message: &str, code: u8) -> u8 {
    eprintln!("evidence-compare: {message}");
    code
}

/// `ns evidence-compare --project DIR --baseline ID [--json|--md]`. Exit 0 pass, 3 fail, 1 usage
/// or a ledger line that is not JSON, 2 a contract failure.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut baseline, mut md) = (String::new(), String::new(), false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" | "--baseline" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                if args[i] == "--project" {
                    v.clone_into(&mut project);
                } else {
                    v.clone_into(&mut baseline);
                }
                i += 2;
            }
            "--json" => {
                md = false;
                i += 1;
            }
            "--md" => {
                md = true;
                i += 1;
            }
            _ => return usage(),
        }
    }
    if project.is_empty() || baseline.is_empty() {
        return usage();
    }
    let Ok(dir) =
        crate::system::fs::resolved(Path::new(&project)).map(|d| d.holds_folder().then_some(d))
    else {
        return die(&format!("cannot read {project}"), 2);
    };
    let Some(dir) = dir else {
        return die(&format!("cannot read {project}"), 2);
    };
    let Ok(site) = Site::open(&dir, super::named_shift()) else {
        return die(&format!("cannot read {project}"), 2);
    };
    match compare(&site, &baseline) {
        Ok(c) => {
            print!("{}", if md { c.markdown() } else { c.json() });
            if c.pass {
                0
            } else {
                3
            }
        }
        Err((code, message)) => die(&message, code),
    }
}
