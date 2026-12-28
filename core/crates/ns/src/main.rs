//! `ns`: the Nightshift command line. It names the operation and hands it the arguments; every
//! operation lives in the application layer.

use std::process::ExitCode;

/// The status of a command whose reader went away, as a shell reports a broken pipe.
const READER_GONE: i32 = 141;

/// A reader that closes the pipe (`ns status | head -1`) is the end of the output, not a failure
/// to report: the command ends quietly instead of printing a panic.
fn end_quietly_when_the_reader_is_gone() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let said = panic
            .payload()
            .downcast_ref::<String>()
            .map_or("", String::as_str);
        if said.starts_with("failed printing to stdout") {
            std::process::exit(READER_GONE);
        }
        report(panic);
    }));
}

fn main() -> ExitCode {
    end_quietly_when_the_reader_is_gone();
    nightshift_infra::keep_own_handles();
    nightshift_application::connect(nightshift_infra::adapters());
    let mut args = std::env::args().skip(1);
    let Some(verb) = args.next() else {
        eprintln!("ns: name a verb; ns help lists them");
        return ExitCode::from(2);
    };
    let rest: Vec<String> = args.collect();
    if verb == nightshift_application::UI_VERB {
        return ExitCode::from(nightshift_http::run(&rest));
    }
    if verb == nightshift_application::INSTALL_UI_VERB {
        return ExitCode::from(nightshift_application::app::updates::install_ui_verb(&rest));
    }
    if let Some(code) = nightshift_application::run(&verb, &rest) {
        return ExitCode::from(code);
    }
    eprintln!("ns: {}", nightshift_application::no_command(&verb));
    ExitCode::from(2)
}
