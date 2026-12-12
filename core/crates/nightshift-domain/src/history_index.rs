//! The archive's history index: one `## <folder> — <title> (<version>)` section a filed shift,
//! each with `Key: value` lines, and a condensed history section that is not a shift.

/// The section that holds condensed history.
const CONDENSED: &str = "Condensed history";

/// One filed shift as its index entry records it; a field the entry leaves out is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FiledShift {
    pub folder: String,
    pub title: String,
    pub version: Option<String>,
    /// The entry's `Key: value` lines, each key lowercase, the last of a key kept.
    pub fields: Vec<(String, String)>,
    pub host_line: Option<String>,
    pub host: Option<String>,
    pub shift_id: Option<String>,
    pub work_target: Option<String>,
    pub branch: Option<String>,
    pub base: Option<String>,
}

impl FiledShift {
    /// The value of the field `key`, lowercase.
    #[must_use]
    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned()).filter(|t| !t.is_empty())
}

/// `Title (0.1.0)`: a title, a space, and a version in brackets at the end.
fn versioned(text: &str) -> Option<(String, String)> {
    let inner = text.strip_suffix(')')?;
    let open = inner.rfind('(')?;
    let (before, version) = (&inner[..open], &inner[open + 1..]);
    let title = before.trim();
    (open > 0
        && !version.is_empty()
        && !version.contains(')')
        && !title.is_empty()
        && before.trim_end() != before)
        .then(|| (title.to_owned(), version.to_owned()))
}

fn heading(text: &str) -> (String, String, Option<String>) {
    let split = [" — ", " - "].iter().find_map(|m| text.split_once(m));
    let (folder, right) = split.map_or((text.trim(), text.trim()), |(f, r)| (f.trim(), r.trim()));
    match versioned(right) {
        Some((title, version)) => (folder.to_owned(), title, Some(version)),
        None => (
            folder.to_owned(),
            if right.is_empty() {
                folder.to_owned()
            } else {
                right.to_owned()
            },
            None,
        ),
    }
}

fn host_parts(shift: &mut FiledShift, value: &str) {
    let bits: Vec<&str> = value.split(" · ").collect();
    if let Some(rest) = bits.iter().find_map(|b| b.strip_prefix("branch ")) {
        match rest.rsplit_once(" from ") {
            Some((branch, base)) => {
                shift.branch = some(branch.trim());
                shift.base = some(base.trim());
            }
            None => shift.branch = some(rest.trim()),
        }
    }
    shift.host_line = Some(value.to_owned());
    shift.host = bits.first().and_then(|b| some(b.trim()));
    shift.shift_id = bits
        .iter()
        .find_map(|b| b.strip_prefix("shift "))
        .and_then(|s| some(s.trim()));
    shift.work_target = bits
        .iter()
        .find_map(|b| b.strip_prefix("work target:"))
        .and_then(|t| some(t.trim()));
}

fn entry(head: &str, body: &str) -> FiledShift {
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in body.lines().map(str::trim) {
        if line.starts_with("```") {
            continue;
        }
        let Some(at) = line.find(": ").filter(|at| *at > 0) else {
            continue;
        };
        let key = line[..at].trim().to_lowercase();
        let value = line[at + 2..].trim().to_owned();
        match fields.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = value,
            None => fields.push((key, value)),
        }
    }
    let (folder, title, version) = heading(head);
    let mut shift = FiledShift {
        folder,
        title,
        version,
        fields,
        ..FiledShift::default()
    };
    if let Some(host) = shift.field("host").map(str::to_owned) {
        host_parts(&mut shift, &host);
    }
    shift
}

/// The filed shifts in the order the index lists them, and the condensed history when it has one.
#[must_use]
pub fn parse(text: &str) -> (Vec<FiledShift>, Option<String>) {
    let mut entries = Vec::new();
    let mut condensed = None;
    let mut parts = text.split("\n## ");
    let first = parts.next().unwrap_or("");
    let sections = first.strip_prefix("## ").into_iter().chain(parts);
    for part in sections {
        let (head, body) = part.split_once('\n').unwrap_or((part, ""));
        let head = head.trim();
        if head.is_empty() {
            continue;
        }
        if head == CONDENSED {
            condensed = some(body.trim());
            continue;
        }
        entries.push(entry(head, body));
    }
    (entries, condensed)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn an_index_reads_each_shift_and_its_host_line() {
        let text = "# History\n\n## 2026-11-18 — Export notes (0.53.0)\n\nObjective: ship it\nHost: claude · shift abc · work target: /w · branch shift/x from main\n\n## Condensed history\n\nOlder nights.\n";
        let (entries, condensed) = parse(text);
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(
            (e.folder.as_str(), e.title.as_str(), e.version.as_deref()),
            ("2026-11-18", "Export notes", Some("0.53.0"))
        );
        assert_eq!(e.field("objective"), Some("ship it"));
        assert_eq!(
            (
                e.host.as_deref(),
                e.shift_id.as_deref(),
                e.work_target.as_deref()
            ),
            (Some("claude"), Some("abc"), Some("/w"))
        );
        assert_eq!(
            (e.branch.as_deref(), e.base.as_deref()),
            (Some("shift/x"), Some("main"))
        );
        assert_eq!(condensed.as_deref(), Some("Older nights."));
    }
}
