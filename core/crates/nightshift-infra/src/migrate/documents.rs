//! Settings and records as JSON: finding, renaming and dropping a key.

use std::path::Path;

use nightshift_domain::migrate::Record;
use serde_json::Value;

/// The parsed settings file cached for `file`, loaded with `load` on first use.
pub(super) fn cached_doc<'d>(
    docs: &'d mut Vec<(String, Value)>,
    file: &str,
    load: impl FnOnce() -> Option<Value>,
) -> Option<&'d mut Value> {
    let i = if let Some(i) = docs.iter().position(|(f, _)| f == file) {
        i
    } else {
        docs.push((file.to_owned(), load()?));
        docs.len() - 1
    };
    Some(&mut docs[i].1)
}

/// One earlier setting name `oldv` of `newv` in `doc`: renamed when `newv` is absent, dropped
/// when it holds the same value, else a conflict naming `rel`, the file found, and `to`, its
/// current path.
pub(super) fn renamed_setting(
    doc: &mut Value,
    (rel, to): (&str, &str),
    oldv: &str,
    newv: &str,
    out: &mut Vec<Record>,
) {
    let Some(was) = at(doc, oldv).cloned() else {
        return;
    };
    match at(doc, newv).cloned() {
        None => {
            out.push(Record::Rename(
                to.to_owned(),
                oldv.to_owned(),
                newv.to_owned(),
            ));
            rename_key(doc, oldv, newv);
        }
        Some(now)
            if nightshift_domain::json::canonical(&now)
                == nightshift_domain::json::canonical(&was) =>
        {
            out.push(Record::Drop(
                to.to_owned(),
                oldv.to_owned(),
                newv.to_owned(),
            ));
            drop_key(doc, oldv);
        }
        Some(_) => out.push(Record::Conflict(
            rel.to_owned(),
            to.to_owned(),
            format!("holds both {oldv} and {newv} with different values"),
        )),
    }
}

/// Whether a path names a Markdown file, by its extension as written.
pub(super) fn is_md(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e == "md")
}

/// The value at a dotted path.
pub(super) fn at<'v>(doc: &'v Value, dotted: &str) -> Option<&'v Value> {
    dotted.split('.').try_fold(doc, |v, part| v.get(part))
}

/// The setting at the dotted path `from` moved to `to`, a name beside it in the same block.
pub(super) fn rename_key(doc: &mut Value, from: &str, to: &str) {
    let (parent, old) = from.rsplit_once('.').map_or(("", from), |(p, l)| (p, l));
    let new = to.rsplit_once('.').map_or(to, |(_, l)| l);
    let target = if parent.is_empty() {
        Some(doc)
    } else {
        parent.split('.').try_fold(doc, |v, part| v.get_mut(part))
    };
    if let Some(Value::Object(map)) = target {
        if let Some(v) = map.remove(old) {
            map.insert(new.to_owned(), v);
        }
    }
}

pub(super) fn drop_key(doc: &mut Value, dotted: &str) {
    let (parent, last) = dotted
        .rsplit_once('.')
        .map_or(("", dotted), |(p, l)| (p, l));
    let target = if parent.is_empty() {
        Some(doc)
    } else {
        parent.split('.').try_fold(doc, |v, part| v.get_mut(part))
    };
    if let Some(Value::Object(map)) = target {
        map.remove(last);
    }
}
