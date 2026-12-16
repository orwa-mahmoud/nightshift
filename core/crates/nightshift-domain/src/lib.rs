//! Nightshift's records and rules as pure logic. Nothing here touches the file system, a process
//! or the clock: callers pass what they read through the small views each module declares.

/// Append formatted text to a `String`, which accepts every write.
#[macro_export]
macro_rules! put {
    ($out:expr, $($arg:tt)*) => {
        $out.write_fmt(format_args!($($arg)*)).expect("a String accepts every write")
    };
}

pub mod agent_facts;
pub mod agent_identity;
pub mod archive;
pub mod ask;
pub mod attachment;
pub mod attempts;
pub mod attestation;
pub mod base64;
pub mod board;
pub mod budget;
pub mod calendar;
pub mod catalog;
pub mod character;
pub mod chat;
pub mod cksum;
pub mod cleanup;
pub mod council;
pub mod database;
pub mod decision;
pub mod defaults;
pub mod delegation;
pub mod done_criteria;
pub mod draft;
pub mod elevation;
pub mod events;
pub mod evidence;
pub mod evidence_compare;
pub mod evidence_ledger;
pub mod file_map;
pub mod find;
pub mod finding;
pub mod gate;
pub mod hardhat_heredoc;
pub mod hardhat_lex;
pub mod hardhat_text;
pub mod history;
pub mod history_index;
pub mod inbox;
pub mod item_order;
pub mod json;
pub mod launch;
pub mod layout;
pub mod lifecycle;
pub mod loop_guard;
pub mod migrate;
pub mod morning_read;
pub mod naming;
pub mod nav;
pub mod normalize;
pub mod observed;
pub mod path_text;
pub mod pauses;
pub mod plan;
pub mod plan_edit;
pub mod plan_records;
pub mod policy;
pub mod preflight_needs;
pub mod project;
pub mod punch;
pub mod receipt_cells;
pub mod receipt_sessions;
pub mod receipt_text;
pub mod receipts_index;
pub mod record;
pub mod resolve;
pub mod retention;
pub mod review;
pub mod roster;
pub mod rules;
pub mod run_records;
pub mod run_review;
pub mod run_timeline;
pub mod schedule;
pub mod scheduled;
pub mod screens;
pub mod session_spend;
pub mod session_words;
pub mod sharing;
pub mod shift_estimate;
pub mod spans;
pub mod state_kind;
pub mod status;
pub mod support_bundle;
pub mod time_states;
pub mod timeline;
pub mod url_text;
pub mod usage;
pub mod usage_read;
pub mod usage_rollup;
pub mod usage_scan;
pub mod usage_section;
pub mod usage_turns;
pub mod watch_reason;
pub mod work_order;
pub mod worker_choice;
pub mod worker_seats;
pub mod xml_text;
