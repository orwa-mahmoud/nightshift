//! `ns remote-control [--on]`: read, or turn on, Remote Control for every Claude Code session. The
//! setting is `remoteControlAtStartup` in the owner's Claude Code user settings; `--on` sets it in
//! place and keeps every other byte of the file, and a result that does not read back as an object
//! with the key true is put back as it was. Exit 0 on or set, 1 usage, 2 refused.

use std::fs;
use std::path::Path;

use nightshift_domain::remote_control::{turned_on, value, KEY};
use nightshift_infra::host_checks::claude_user_settings;

fn refuse(detail: &str) -> u8 {
    println!("refuse remote-control {detail}");
    println!("repair The /config toggle \"Enable Remote Control for all sessions\" does the same.");
    2
}

fn read_back(file: &Path) -> Option<&'static str> {
    fs::read_to_string(file).ok().as_deref().and_then(value)
}

/// `ns remote-control [--on]`.
pub fn run(args: &[String]) -> u8 {
    let on = match args {
        [] => false,
        [flag] if flag == "--on" => true,
        _ => {
            eprintln!("remote-control: usage: remote-control [--on]");
            return 1;
        }
    };
    let file = claude_user_settings();
    let shown = file.display().to_string();
    let mut state = "absent";
    if fs::symlink_metadata(&file).is_ok() || file.exists() {
        let Ok(text) = fs::read_to_string(&file).map_err(|_| ()).and_then(|t| {
            if file.is_file() {
                Ok(t)
            } else {
                Err(())
            }
        }) else {
            return refuse(&format!("{shown} is not a readable file; left as it was"));
        };
        let Some(v) = value(&text) else {
            return refuse(&format!("{shown} is not valid JSON; left as it was"));
        };
        state = v;
    }
    match state {
        "not-object" => return refuse(&format!("{shown} is not a JSON object; left as it was")),
        "other" => {
            return refuse(&format!(
                "{KEY} in {shown} is not true or false; left as it was"
            ))
        }
        "true" => {
            println!("ok remote-control on {shown}");
            return 0;
        }
        _ => {}
    }
    if !on {
        println!("ok remote-control off {shown}");
        return 0;
    }
    if !file.exists() {
        if let Some(dir) = file.parent() {
            if fs::create_dir_all(dir).is_err() {
                return refuse(&format!("cannot create the folder of {shown}"));
            }
        }
        if fs::write(&file, format!("{{\n  \"{KEY}\": true\n}}\n")).is_err() {
            return refuse(&format!("cannot write {shown}"));
        }
        if read_back(&file) != Some("true") {
            if let Err(e) = fs::remove_file(&file) {
                eprintln!("remote-control: {shown} was not removed: {e}");
            }
            return refuse(&format!("could not write {shown} as JSON"));
        }
        println!("ok remote-control set in {shown}; it takes effect in the next session you start");
        return 0;
    }
    let Ok(original) = fs::read_to_string(&file) else {
        return refuse(&format!("cannot read {shown}"));
    };
    let Some(updated) = turned_on(&original, state).filter(|u| *u != original) else {
        return refuse(&format!("could not place {KEY} in {shown}; left as it was"));
    };
    if fs::write(&file, &updated).is_err() {
        return refuse(&format!("cannot write {shown}"));
    }
    if read_back(&file) != Some("true") {
        if let Err(e) = fs::write(&file, &original) {
            eprintln!("remote-control: {shown} was not put back: {e}");
        }
        return refuse(&format!(
            "{shown} did not read back with {KEY} true; put back as it was"
        ));
    }
    println!("ok remote-control set in {shown}; it takes effect in the next session you start");
    0
}
