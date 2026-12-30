//! The tables the plugin ships: where the state folder keeps each file, and how long each lives.

use std::sync::LazyLock;

use nightshift_domain::layout::{LayoutTable, TableError};

/// The layout table the plugin ships beside its library, compiled in so the binary needs no file
/// beside it to know where state lives.
pub const LAYOUT_TABLE: &str =
    include_str!("../../../../../plugins/nightshift/lib/state-layout.tsv");

/// The lifecycle of every file the layout names, shipped beside the layout table and compiled in.
pub const LIFECYCLE_TABLE: &str =
    include_str!("../../../../../plugins/nightshift/lib/file-lifecycle.tsv");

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
        layout,
    )?)
}

/// The shipped layout table, read once for the whole process.
///
/// # Errors
/// A row of the shipped table that cannot be read.
pub fn layout_table() -> Result<&'static LayoutTable, TableError> {
    static TABLE: LazyLock<Result<LayoutTable, TableError>> =
        LazyLock::new(|| LayoutTable::parse(LAYOUT_TABLE));
    TABLE.as_ref().map_err(Clone::clone)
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
