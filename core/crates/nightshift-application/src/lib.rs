//! Nightshift's application operations: every verb, hook and watchman the plugin, schedules and
//! the app call. They sit above the core's domain and its infrastructure adapters; the `ns`
//! executable and the app reach the core only through them.

#![cfg_attr(
    test,
    allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "a test prepares and reads the disk from outside the program"
    )
)]

#[macro_use]
extern crate nightshift_domain;

pub mod app;
pub mod attestation;
pub mod casting;
pub mod checkout;
pub mod crew;
pub mod filing;
pub mod host;
pub mod installed;
pub mod planning;
pub mod project;
pub mod receipt;
pub mod record;
pub mod rules;
pub mod shift;
pub mod system;

pub use crate::system::connect;

/// The verb that serves the app; the core's HTTP server answers it, not the dispatcher.
pub const UI_VERB: &str = "ui";

/// The verb that installs the core; the launchers answer it themselves, before any core exists.
pub const INSTALL_CORE_VERB: &str = "install-core";

/// The verb that installs, pins and removes the app's screens in the per-user store; the
/// launchers answer it themselves, with no core.
pub const INSTALL_UI_VERB: &str = "install-ui";

/// The version this core was built as: `core/version.txt`, which the core's release writes, unless
/// the build names another in `NIGHTSHIFT_CORE_VERSION`. `ns version` prints it, and the installer
/// checks it.
pub const CORE_VERSION: &str = match option_env!("NIGHTSHIFT_CORE_VERSION") {
    Some(v) => v,
    None => include_str!("../../../version.txt").trim_ascii(),
};
mod at_once;
mod dispatch;
mod hooks;
pub mod host_registry;
mod kept;
pub mod left_worktrees;
pub mod leftovers;
pub mod told_changes;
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
    if let Some(line) = verbs::replaced::line(verb, args) {
        eprintln!("{line}");
        return Some(verbs::replaced::USAGE);
    }
    verbs::find(verb).map(|operation| operation(args))
}

/// That `ns` has no command named `said`, and the ones like it.
#[must_use]
pub fn no_command(said: &str) -> String {
    verbs::no_command(said)
}
