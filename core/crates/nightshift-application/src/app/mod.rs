//! The operations the app calls: what each screen reads and each action it takes, as typed
//! answers. The transport (the HTTP server) turns them into responses; nothing here knows it.

pub mod contract;
pub mod folders;
pub mod plugin;
pub mod projects;
pub mod settings;
