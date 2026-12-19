//! `ns evidence-unavailable`: apply an item's unavailable setting when its evidence could not be
//! produced. Exit 0 applied, 1 usage or no such item.

use std::path::Path;

use nightshift_infra::evidence;
use nightshift_infra::site::Site;

const USAGE: &str = include_str!("../../usage/evidence-unavailable.txt");

fn fail(message: &str) -> u8 {
    eprintln!("evidence-unavailable: {message}");
    1
}

/// `ns evidence-unavailable --project DIR --item LABEL --reason TEXT`.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut item, mut reason) = (String::new(), String::new(), String::new());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--item" | "--reason") => {
                let Some(v) = args.get(i + 1) else {
                    return fail(&format!("{a} needs a value"));
                };
                let slot = match a {
                    "--project" => &mut project,
                    "--item" => &mut item,
                    _ => &mut reason,
                };
                v.clone_into(slot);
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}")),
        }
    }
    if project.is_empty() {
        return fail("--project is required");
    }
    if item.is_empty() {
        return fail("--item is required");
    }
    let project = project.strip_suffix('/').unwrap_or(&project);
    let applied = Site::open(Path::new(project), super::named_shift())
        .ok()
        .and_then(|site| evidence::unavailable(&site, &item, &reason));
    match applied {
        Some(mode) => {
            println!("{mode}");
            0
        }
        None => fail(&format!("no such item: {item}")),
    }
}
