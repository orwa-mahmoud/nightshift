//! `ns`: every verb the plugin, its hooks, schedules and the app call, in one executable.

#[macro_use]
extern crate nightshift_domain;

mod dispatch;
mod hooks;
mod verbs;
mod watchman;

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(verb) = args.next() else {
        eprintln!("ns: name a verb; ns help lists them");
        return ExitCode::from(2);
    };
    let rest: Vec<String> = args.collect();
    if verb == "dispatch" {
        return ExitCode::from(dispatch::run(&rest));
    }
    let Some(run) = verbs::find(&verb) else {
        eprintln!("ns: unknown verb: {verb}");
        return ExitCode::from(2);
    };
    ExitCode::from(run(&rest))
}
