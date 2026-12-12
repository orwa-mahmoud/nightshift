//! Nightshift's records and rules as pure logic. Nothing here touches the file system, a process
//! or the clock: callers pass what they read through the small views each module declares.

pub mod budget;
pub mod check_items;
pub mod decision;
pub mod defaults;
pub mod inbox;
pub mod json;
pub mod layout;
pub mod naming;
pub mod pauses;
pub mod policy;
pub mod punch;
pub mod receipt_cells;
pub mod receipt_sessions;
pub mod receipt_text;
pub mod record;
pub mod resolve;
pub mod rules;
pub mod session_words;
pub mod usage;
pub mod usage_read;
pub mod usage_scan;
pub mod usage_section;
pub mod usage_turns;
