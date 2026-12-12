//! Nightshift's application operations: every verb, hook and watchman the plugin, schedules and
//! the app call. They sit above the core's domain and its infrastructure adapters; the `ns`
//! executable and the app reach the core only through them.

#[macro_use]
extern crate nightshift_domain;

pub mod app;

/// The verb that serves the app; the core's HTTP server answers it, not the dispatcher.
pub const UI_VERB: &str = "ui";
mod dispatch;
mod hooks;
pub mod ports;
mod verbs;
mod watchman;

/// Run `verb` with `args` as the `ns` command line names them: `dispatch` resolves a project and
/// host first, every other verb runs as given. The exit status, or `None` for a verb no operation
/// answers.
#[must_use]
pub fn run(verb: &str, args: &[String]) -> Option<u8> {
    if verb == "dispatch" {
        return Some(dispatch::run(args));
    }
    verbs::find(verb).map(|operation| operation(args))
}
