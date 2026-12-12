//! `ns`: the Nightshift command line. It names the operation and hands it the arguments; every
//! operation lives in the application layer.

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(verb) = args.next() else {
        eprintln!("ns: name a verb; ns help lists them");
        return ExitCode::from(2);
    };
    let rest: Vec<String> = args.collect();
    if verb == nightshift_application::UI_VERB {
        return ExitCode::from(nightshift_http::run(&rest));
    }
    if let Some(code) = nightshift_application::run(&verb, &rest) {
        return ExitCode::from(code);
    }
    eprintln!("ns: unknown verb: {verb}");
    ExitCode::from(2)
}
