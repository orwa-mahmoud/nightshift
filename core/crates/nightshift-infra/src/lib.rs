//! Nightshift's adapters: the state folder on disk, workspace links and the layout table the
//! plugin ships.

#[macro_use]
extern crate nightshift_domain;

pub mod active;
pub mod agent_edits;
pub mod agent_news;
pub mod agent_process;
pub mod agents;
pub mod agents_config;
pub mod allowance;
pub mod app_store;
pub mod architecture;
pub mod archive;
pub mod archive_files;
pub mod archive_filing;
pub mod archive_journal;
pub mod ask_owner;
pub mod attestation;
pub mod bases;
pub mod branches;
pub mod carry_forward;
pub mod cast;
pub mod catalog;
pub mod catalog_shape;
pub mod chat_wire;
pub mod checkouts;
pub mod clock;
pub mod closing;
pub mod codex_chat;
pub mod commit_credit;
pub mod competition;
pub mod computer;
pub mod computer_use;
pub mod control;
pub mod conversation_size;
pub mod conversations;
pub mod coordinator;
pub mod core_fetch;
pub mod core_release;
pub mod deadline;
pub mod decision_pages;
pub mod decisions;
pub mod decisions_table;
pub mod disk_use;
pub mod doctor;
pub mod download;
pub mod drafts;
pub mod elevation;
pub mod events;
pub mod evidence;
pub mod evidence_compare;
pub mod fence;
pub mod file_map;
pub mod filed_copies;
pub mod filed_drafts;
pub mod filed_shift;
pub mod filing_git;
pub mod filing_links;
pub mod findings;
pub mod folder_move;
pub mod gate_usage;
pub mod git;
pub mod growing_file;
pub mod handoff;
pub mod handover;
pub mod hardhat;
mod hardhat_clean;
pub mod hardhat_command;
mod hardhat_git;
pub mod history;
pub mod history_rules;
pub mod hook_io;
pub mod hooks_seen;
pub mod host_adapter;
pub mod host_checks;
pub mod hosts;
pub mod idle;
pub mod ids;
pub mod ignored;
pub mod installs;
pub mod integration;
pub mod judging;
pub mod keep_folder;
pub mod keychain;
pub mod labels;
pub mod lease;
pub mod limits;
pub mod list_history;
pub mod lock;
pub mod loop_guard;
pub mod made_again;
pub mod messages;
pub mod migrate;
pub mod morning;
pub mod named_files;
pub mod notify;
pub mod observed;
pub mod offered_models;
pub mod old_versions;
pub mod older_records;
pub mod open_calls;
pub mod open_files;
pub mod own_work;
pub mod owner_request;
pub mod ownership;
pub mod paths;
pub mod person;
pub mod plan_choice;
pub mod plan_record;
pub mod plan_room;
pub mod plans;
pub mod plugin;
pub mod policy_view;
pub mod policy_write;
pub mod preflight_needs;
pub mod prefs;
#[cfg(unix)]
mod proc_files;
pub mod process;
pub mod profile;
pub mod progress;
pub mod project_disk;
pub mod projects;
pub mod prompt;
pub mod provision;
pub mod pulse;
pub mod punch_file;
pub mod purge;
pub mod reading;
pub mod receipt_files;
pub mod receipt_ledger;
pub mod receipts;
pub mod receipts_ignore;
pub mod receipts_index;
pub mod record_files;
pub mod record_index;
pub mod record_watch;
pub mod records;
pub mod records_move;
pub mod recovery;
pub mod registrations;
pub mod repositories;
pub mod resources;
pub mod retention;
pub mod review_record;
pub mod review_steps;
pub mod reviews;
pub mod revise;
pub mod revision;
pub mod revival;
pub mod room;
pub mod rule_change;
pub mod rule_values;
pub mod rules_check;
pub mod rules_loader;
pub mod running_programs;
pub mod said;
pub mod scaffold;
pub mod schedule_starts;
pub mod scratch;
pub mod screens_fetch;
pub mod screens_store;
pub mod settings_view;
pub mod setup;
pub mod shared_records;
pub mod shared_shift;
pub mod shared_text;
pub mod sharing;
pub mod shift_branch;
pub mod shift_end;
pub mod shift_folder;
pub mod shift_history;
pub mod shift_log;
pub mod shift_page;
pub mod shift_records;
pub mod shift_spend;
pub mod shifts;
pub mod site;
pub mod skills;
pub mod sqlite;
pub mod starting;
pub mod state_dir;
pub mod status;
pub mod stuck_state;
pub mod subagent_work;
pub mod templates;
pub mod time_states;
pub mod tool_selection;
pub mod trail;
pub mod turn;
pub mod unfinished;
pub mod updates;
pub mod uploads;
pub mod usage;
pub mod verdicts;
pub mod waiting;
pub mod watch;
pub mod watchman_start;
pub mod work_mode;
pub mod work_target;
pub mod worker;
pub mod worker_block;
pub mod workspace;
pub mod worktree_aside;
pub mod worktree_build;
pub mod worktree_choice;
pub mod worktree_cleanup;
pub mod worktree_contents;
pub mod worktree_release;
pub mod write;
pub mod zones;

use nightshift_domain::layout::{LayoutTable, TableError};

/// The layout table the plugin ships beside its library, compiled in so the binary needs no file
/// beside it to know where state lives.
pub const LAYOUT_TABLE: &str = include_str!("../../../../plugins/nightshift/lib/state-layout.tsv");

/// The lifecycle of every file the layout names, shipped beside the layout table and compiled in.
pub const LIFECYCLE_TABLE: &str =
    include_str!("../../../../plugins/nightshift/lib/file-lifecycle.tsv");

/// The shipped lifecycle table, read and matched against the shipped layout.
///
/// # Errors
/// A row of either shipped table that cannot be read, or a key on one side only.
pub fn lifecycle_table() -> Result<
    std::collections::BTreeMap<String, nightshift_domain::lifecycle::FileClass>,
    Box<dyn std::error::Error>,
> {
    let layout = layout_table()?;
    Ok(nightshift_domain::lifecycle::parse(
        LIFECYCLE_TABLE,
        &layout,
    )?)
}

/// The shipped layout table, read.
///
/// # Errors
/// A row of the shipped table that cannot be read.
pub fn layout_table() -> Result<LayoutTable, TableError> {
    LayoutTable::parse(LAYOUT_TABLE)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shipped_tables_name_the_same_files() {
        if let Err(e) = super::lifecycle_table() {
            panic!("{e}");
        }
    }
}
