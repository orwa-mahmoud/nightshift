//! A call that uses a name `ns` no longer takes: a usage error of one line that gives the current
//! name, and nothing runs.

use nightshift_domain::replaced::{in_call, Replaced};

/// The exit status of a call that uses a name `ns` no longer takes.
pub const USAGE: u8 = 2;

/// The line for a call of `verb` with `args` that uses a name `ns` no longer takes; `None` for any
/// other call.
pub fn line(verb: &str, args: &[String]) -> Option<String> {
    in_call(verb, args).map(|replaced| match replaced {
        Replaced::Verb { old, now } => {
            format!("ns: {old} is now {now}; ns {now} --help says what it takes")
        }
        Replaced::Flag { verb, old, now } => format!("ns {verb}: {old} is now {now}"),
        Replaced::Variable { old, now } => format!("ns: {old} is now {now}"),
    })
}
