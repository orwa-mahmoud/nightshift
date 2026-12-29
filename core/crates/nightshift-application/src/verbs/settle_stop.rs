//! `ns settle-stop`: closes a stopped shift's item figures from the transcripts. `ns stop-shift`
//! starts it in the background once the stop-work order is written, so Stop itself does not wait
//! on a long conversation.

use std::path::Path;

use crate::project::site::Site;
use crate::shift::gate_usage;

/// `ns settle-stop <workspace> <shift> <at>`.
pub fn run(args: &[String]) -> u8 {
    let [workspace, shift, at] = args else {
        eprintln!("settle-stop: usage: ns settle-stop <workspace> <shift> <at>");
        return 2;
    };
    let Ok(at) = at.parse::<i64>() else {
        eprintln!("settle-stop: the stop time is not a moment: {at}");
        return 2;
    };
    let selected = (!shift.is_empty()).then(|| shift.clone());
    match Site::open(Path::new(workspace), selected) {
        Ok(site) => {
            gate_usage::settle_after_stop(&site, at);
            0
        }
        Err(e) => {
            eprintln!("settle-stop: the site at {workspace} did not open: {e}");
            1
        }
    }
}
