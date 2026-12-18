//! Migrating settings: fields renamed or retired in the rules and the shift policies.

use super::{at, cached_doc, fs, is_plain_file, renamed_setting, Plan, Record, RowKind, Value};

impl Plan<'_> {
    /// Settings blocks under their current names, then settings no version reads.
    pub(super) fn settings(&self, out: &mut Vec<Record>) {
        let mut docs: Vec<(String, Value)> = Vec::new();
        self.renamed_settings(&mut docs, out);
        self.retired_settings(&mut docs, out);
    }

    /// Each field key's earlier names: renamed, dropped as a duplicate, or a conflict.
    pub(super) fn renamed_settings(&self, docs: &mut Vec<(String, Value)>, out: &mut Vec<Record>) {
        for fkey in self.kind_keys(RowKind::Field) {
            self.renamed_field(&fkey, docs, out);
        }
    }

    /// One field key's earlier names in the settings file it lives in.
    pub(super) fn renamed_field(
        &self,
        fkey: &str,
        docs: &mut Vec<(String, Value)>,
        out: &mut Vec<Record>,
    ) {
        let paths = self.paths(fkey);
        let Some((last, earlier)) = paths.split_last() else {
            return;
        };
        let Some((file, newv)) = last.split_once('#') else {
            return;
        };
        let Some(rel) = self.live_file(file).filter(|r| is_plain_file(&self.abs(r))) else {
            return;
        };
        let to = self.cur(file).unwrap_or_default();
        let Some(doc) = cached_doc(docs, file, || self.field_doc(&rel, &to, out)) else {
            return;
        };
        for old in earlier {
            let oldv = old.split_once('#').map_or(old.as_str(), |(_, v)| v);
            renamed_setting(doc, (&rel, &to), oldv, newv, out);
        }
    }

    /// The settings file at `rel`, or a conflict for `to` when it is not readable JSON.
    pub(super) fn field_doc(&self, rel: &str, to: &str, out: &mut Vec<Record>) -> Option<Value> {
        let text = fs::read_to_string(self.abs(rel)).ok()?;
        let doc = serde_json::from_str::<Value>(&text).ok();
        if doc.is_none() {
            out.push(Record::Conflict(
                rel.to_owned(),
                to.to_owned(),
                "is not readable JSON, so its settings cannot be checked".into(),
            ));
        }
        doc
    }

    /// The settings file at `rel`, when it is readable JSON.
    pub(super) fn json_doc(&self, rel: &str) -> Option<Value> {
        let text = fs::read_to_string(self.abs(rel)).ok()?;
        serde_json::from_str::<Value>(&text).ok()
    }

    /// Each retired setting still present in its file.
    pub(super) fn retired_settings(&self, docs: &mut Vec<(String, Value)>, out: &mut Vec<Record>) {
        for key in self.kind_keys(RowKind::Retired) {
            for line in self.paths(&key) {
                let Some((file, p)) = line.split_once('#') else {
                    continue;
                };
                let load = || {
                    self.live_file(file)
                        .filter(|r| is_plain_file(&self.abs(r)))
                        .and_then(|rel| self.json_doc(&rel))
                };
                if cached_doc(docs, file, load).is_some_and(|doc| at(doc, p).is_some()) {
                    out.push(Record::Retire(
                        self.cur(file).unwrap_or_default(),
                        p.to_owned(),
                    ));
                }
            }
        }
    }
}
