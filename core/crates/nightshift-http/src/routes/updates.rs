//! Newer versions: what there is, looking again, and putting the app's newer screens in place.

use nightshift_application::app::contract::{error, status, value};
use nightshift_application::app::updates::{self, Look};

use super::Call;
use crate::{ui, Answer, Shared};

fn report(shared: &Shared, look: Look) -> Answer {
    Answer::json(status("ok"), &updates::report(&ui::serving(shared), look))
}

/// The answer when `call` is an updates route; `None` when it is not one.
#[must_use]
pub fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    let all = path == value("UPDATE_PATHS", "updates");
    match call.method {
        "GET" if all => Some(report(shared, Look::WhenDue)),
        "POST" if all => Some(report(shared, Look::Now)),
        "POST" if path == value("UPDATE_PATHS", "screens") => Some(match ui::update(shared) {
            Ok(_) => report(shared, Look::WhenDue),
            Err(e) => {
                eprintln!("ns ui: updating the screens failed: {e}");
                Answer::error(status("internalError"), error("updateFailed"), Some(&e))
            }
        }),
        _ => None,
    }
}
