//! The programs an agent runs in: what each tells Nightshift, what it may do there, and what it has left.

pub mod accounts;
pub mod allowance;
pub mod chat_wire;
pub mod codex_chat;
pub mod conversation_size;
pub mod conversations;
pub mod hardhat;
mod hardhat_clean;
pub mod hardhat_command;
mod hardhat_git;
pub mod hook_io;
pub mod hooks_seen;
pub mod host_adapter;
pub mod host_checks;
pub mod hosts;
pub mod limits;
pub mod loop_guard;
pub mod observed;
pub mod open_calls;
pub mod ownership;
pub mod prompt;
pub mod pulse;
pub mod registrations;
pub mod running_programs;
pub mod told;
pub mod turn;
pub mod usage;
