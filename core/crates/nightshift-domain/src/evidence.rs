//! What an item's `- Evidence:` line asks for: named files, catalog kinds, and how the check, the
//! owner's review and an unavailable file are handled, each falling back to the shift's setting.

/// The value of `key:` on the line: the word after `key:`, or the rest of a `key:value` word.
#[must_use]
pub fn line_value(line: &str, key: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let tag = format!("{key}:");
    for (i, w) in words.iter().enumerate() {
        if *w == tag {
            return words.get(i + 1).copied().unwrap_or("").to_owned();
        }
        if let Some(rest) = w.strip_prefix(tag.as_str()) {
            return rest.to_owned();
        }
    }
    String::new()
}

/// The catalog kinds the line names with `kind:`, each a catalog key, in order.
#[must_use]
pub fn kinds(line: &str) -> Vec<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let v = if *w == "kind:" {
                words.get(i + 1).copied().unwrap_or("")
            } else {
                w.strip_prefix("kind:").unwrap_or("")
            };
            crate::catalog::key_valid(v).then(|| v.to_owned())
        })
        .collect()
}

/// The files the line names in code spans: plain names beside the receipt, no folders.
#[must_use]
pub fn files(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find('`') {
        let after = &rest[at + 1..];
        let Some(end) = after.find('`') else { break };
        let name = &after[..end];
        rest = &after[end + 1..];
        if name.is_empty()
            || name.contains('/')
            || name.contains('\\')
            || name == "."
            || name == ".."
        {
            continue;
        }
        out.push(name.to_owned());
    }
    out
}

/// The setting in force for `field` (`check`, `review` or `unavailable`): the item's, else the
/// shift's, else the default.
#[must_use]
pub fn effective(line: &str, field: &str, shift: &dyn Fn(&str) -> String) -> String {
    let allowed: &[&str] = match field {
        "check" => &["off", "report", "block"],
        "review" => &["off", "on"],
        _ => &["hold", "park", "note"],
    };
    let item = line_value(line, field);
    if allowed.contains(&item.as_str()) {
        return item;
    }
    let own = shift(field);
    if allowed.contains(&own.as_str()) {
        return own;
    }
    match field {
        "unavailable" => if effective(line, "check", shift) == "block" {
            "hold"
        } else {
            "note"
        }
        .to_owned(),
        _ => "off".to_owned(),
    }
}

/// What a receipt records when evidence could not be produced.
#[must_use]
pub fn unavailable_text(line: &str, reason: &str) -> String {
    let names = files(line);
    if names.is_empty() {
        return format!("unavailable — {reason}\n");
    }
    names.iter().fold(String::new(), |out, f| {
        out + f + ": unavailable — " + reason + "\n"
    })
}

/// A file's kind by its name: image, json or text.
#[must_use]
pub fn type_of(name: &str) -> &'static str {
    // As the shell's patterns read it: the extension exactly as written.
    match std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
    {
        Some("png" | "jpg" | "jpeg" | "gif" | "webp") => "image",
        Some("json") => "json",
        _ => "text",
    }
}

/// Whether bytes start like a PNG, JPEG, GIF or WebP image.
#[must_use]
pub fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47])
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"GIF8")
        || (bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP")
}

#[cfg(test)]
mod tests {
    use super::kinds;

    #[test]
    fn a_kind_is_named_by_its_catalog_key_at_any_depth() {
        assert_eq!(
            kinds("- Evidence: kind: ui kind:product/ui/screenshots kind: Bad kind: ../ui"),
            ["ui", "product/ui/screenshots"]
        );
    }
}
