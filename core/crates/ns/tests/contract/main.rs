//! The native core against the shell runtime: every verb and library unit gives the same output
//! and leaves the same files on the same workspace.

mod support;

mod active;
mod architecture;
mod archive_root;
mod check_items;
mod decide;
mod decision;
mod decision_pages;
mod decisions_store;
mod decisions_table;
mod file_map;
mod hosts;
mod inbox;
mod link_workspace;
mod naming;
mod pages;
mod path;
mod plan_new;
mod projects;
mod punch;
mod punch_list;
mod receipt_cells;
mod receipt_files;
mod receipt_ledger;
mod receipt_sessions;
mod receipts;
mod receipts_index;
mod record;
mod rules_load;
mod rules_notice;
mod rules_read;
mod run_page;
mod shift_policy;
mod shift_records;
mod template_status;
mod usage;
mod usage_pauses;
mod usage_read;
mod usage_scan;
mod usage_section;
mod usage_turns;
mod usage_window;
mod work_mode;
mod work_target;
