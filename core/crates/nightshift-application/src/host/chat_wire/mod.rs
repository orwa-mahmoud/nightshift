//! How each host's CLI speaks in a conversation: the words on its command line and the lines it
//! reads and prints. A connector drives a conversation through these; nothing outside a host's
//! connector reads its wire format.

pub mod acp;
pub mod claude;
pub mod codex;
