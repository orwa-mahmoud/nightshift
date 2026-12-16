//! The operations the app calls: what each screen reads and each action it takes, as typed
//! answers. The transport (the HTTP server) turns them into responses; nothing here knows it.

pub mod agents;
pub mod attestation;
pub mod board;
pub mod catalog;
pub mod catalogs;
pub mod characters;
pub mod chat;
pub mod commands;
pub mod connectors;
pub mod contract;
pub mod council;
pub mod delegations;
pub mod drafts;
pub mod find;
pub mod findings;
pub mod folders;
pub mod health;
pub mod history;
pub mod look_up;
pub mod mcp;
pub mod no_screen;
pub mod overview;
pub mod plans;
pub mod plugin;
pub mod projects;
pub mod records;
pub mod retention;
pub mod run_actions;
pub mod runs;
pub mod schedules;
pub mod settings;
pub mod sharing;
pub mod timeline;
pub mod updates;
pub mod verbs;
