//! The history index of filed shifts: its table, a link to it from each filed receipts index,
//! and the entry the archive command writes for each filed folder.

mod entry;
mod table;

pub use entry::{after_filing, without_entry, write_missing};
pub use table::history_table;
