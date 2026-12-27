//! The history index of filed shifts: its table, a link to it from each filed receipts index,
//! and the entry the archive command writes for each filed folder.

mod entry;
mod table;

pub use entry::write_folder;
pub use table::{filed_indexes, history_table};
