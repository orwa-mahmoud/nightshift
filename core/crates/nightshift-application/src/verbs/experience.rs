//! `ns experience`: how the person wants to use Nightshift (the app, the plugin only, or decide
//! later), recorded once in their user folder so Setup never asks twice, and changed any time.

use std::fs;

const USAGE: &str = include_str!("../../usage/experience.txt");
/// The file in the user folder that holds the choice.
const FILE: &str = "experience";
const CHOICES: [&str; 3] = ["app", "plugin", "later"];

/// The choice on record; `None` when nothing was chosen yet.
#[must_use]
pub fn chosen() -> Option<String> {
    let file = nightshift_infra::paths::user_folder()?.join(FILE);
    let word = fs::read_to_string(file).ok()?.trim().to_owned();
    CHOICES.contains(&word.as_str()).then_some(word)
}

/// `ns experience [app|plugin|later]`.
pub fn run(args: &[String]) -> u8 {
    // The dispatcher names the project for every verb that may take one; this one is about the
    // person, so the project is passed over.
    let mut words = args.iter().map(String::as_str);
    let mut choice: Option<&str> = None;
    while let Some(word) = words.next() {
        match word {
            "--project" => {
                words.next();
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            w if CHOICES.contains(&w) && choice.is_none() => choice = Some(w),
            other => {
                eprintln!("experience: {other} is not app, plugin or later");
                return 1;
            }
        }
    }
    let Some(choice) = choice else {
        println!("experience {}", chosen().as_deref().unwrap_or("unset"));
        return 0;
    };
    let Some(folder) = nightshift_infra::paths::user_folder() else {
        eprintln!("experience: there is no user folder to keep the choice in: set HOME");
        return 2;
    };
    let written = fs::create_dir_all(&folder).and_then(|()| {
        nightshift_infra::write::replace(&folder.join(FILE), &format!("{choice}\n"))
    });
    if let Err(e) = written {
        eprintln!(
            "experience: the choice was not kept in {}: {e}",
            folder.display()
        );
        return 2;
    }
    println!("experience {choice}");
    0
}
