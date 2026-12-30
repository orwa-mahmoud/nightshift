//! A record of a project as the tests name it: a list is written `…/punch-list.md` in every test,
//! and read and written here as the files the layout keeps it in.

use std::fs;
use std::path::{Path, PathBuf};

/// The first file of the list written as `path`, `…/punch-list.md`: the contract, unless the list is
/// one file, as it is in a project on an earlier layout.
pub fn first_file(path: &Path) -> PathBuf {
    if path.is_file() || !path.ends_with("punch-list.md") || is_on_an_earlier_layout(path) {
        return path.to_owned();
    }
    path.with_file_name(nightshift_domain::list_files::CONTRACT_FILE)
}

/// Whether the records `path` lies in say a layout that keeps a list in one file.
fn is_on_an_earlier_layout(path: &Path) -> bool {
    path.ancestors()
        .find_map(|dir| fs::read_to_string(dir.join("state-version")).ok())
        .and_then(|said| said.trim().parse::<u32>().ok())
        .is_some_and(|version| version <= nightshift_domain::layout::ONE_FILE_LIST_LAYOUT)
}

/// The text of the record `path`; a list, written `…/punch-list.md`, as one text however it is kept.
pub fn read_record(path: impl AsRef<Path>) -> std::io::Result<String> {
    nightshift_application::connect(nightshift_infra::adapters());
    let first = first_file(path.as_ref());
    if first.ends_with(nightshift_domain::list_files::CONTRACT_FILE) {
        return nightshift_application::shift::punch_file::read(&first);
    }
    fs::read_to_string(first)
}

/// Write `text` as the record `path`; a list, written `…/punch-list.md`, as the files it is kept in. A
/// text with no `## Items` heading is what is left of a damaged list: the contract alone.
pub fn write_record(path: impl AsRef<Path>, text: impl AsRef<[u8]>) -> std::io::Result<()> {
    use nightshift_application::shift::punch_file;
    nightshift_application::connect(nightshift_infra::adapters());
    let (first, text) = (first_file(path.as_ref()), text.as_ref());
    let list = std::str::from_utf8(text)
        .ok()
        .filter(|_| first.ends_with(nightshift_domain::list_files::CONTRACT_FILE));
    let Some(list) = list else {
        return fs::write(first, text);
    };
    if !nightshift_domain::list_files::has_items_heading(list) {
        for item in punch_file::files(&first).iter().skip(1) {
            fs::remove_file(item)?;
        }
        return fs::write(first, text);
    }
    match punch_file::read_if_there(&first)? {
        None => punch_file::create(&first, list),
        Some(before) => punch_file::revise(&first, &before, list).map(|_| ()),
    }
}
