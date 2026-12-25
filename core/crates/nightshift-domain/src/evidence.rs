//! What an item's evidence text asks for: named files, catalog kinds, and how the check, the
//! owner's review and an unavailable file are handled, each falling back to the shift's setting.

/// Every value the text gives `key:`, in order: the word after `key:`, or the rest of a
/// `key:value` word.
fn values<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let tag = format!("{key}:");
    words
        .iter()
        .enumerate()
        .filter_map(|(i, word)| match word.strip_prefix(tag.as_str())? {
            "" => words.get(i + 1).copied(),
            value => Some(value),
        })
        .collect()
}

/// The catalog kinds the text names with `kind:`, each a catalog key, once and in order.
#[must_use]
pub fn kinds(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in values(text, "kind") {
        if crate::catalog::key_valid(key) && !out.iter().any(|k| k == key) {
            out.push(key.to_owned());
        }
    }
    out
}

/// Whether the words of a code span name a file beside the receipt. Words with a space in them are
/// a command, such as `cargo test`, unless they end with a file's extension.
fn names_a_file(span: &str) -> bool {
    if span.is_empty() || span.contains(['/', '\\']) || span == "." || span == ".." {
        return false;
    }
    !span.contains(char::is_whitespace)
        || std::path::Path::new(span)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| !e.is_empty() && !e.contains(char::is_whitespace))
}

/// The files the text names in code spans, once and in order: plain names beside the receipt, no
/// folders. A span opens and closes on one line.
#[must_use]
pub fn files(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while let Some((_, after)) = rest.split_once('`') {
            let Some((span, further)) = after.split_once('`') else {
                break;
            };
            rest = further;
            if names_a_file(span) && !out.iter().any(|f| f == span) {
                out.push(span.to_owned());
            }
        }
    }
    out
}

/// The setting in force for `field` (`check`, `review` or `unavailable`): the item's, else the
/// shift's, else the default. When an item's lines differ, the strictest holds for the item.
#[must_use]
pub fn effective(text: &str, field: &str, shift: &dyn Fn(&str) -> String) -> String {
    // From the loosest to the strictest.
    let allowed: &[&str] = match field {
        "check" => &["off", "report", "block"],
        "review" => &["off", "on"],
        _ => &["note", "park", "hold"],
    };
    let strictness = |value: &str| allowed.iter().position(|a| *a == value);
    let item = values(text, field).into_iter().filter_map(strictness).max();
    if let Some(at) = item.or_else(|| strictness(&shift(field))) {
        return allowed[at].to_owned();
    }
    match field {
        "unavailable" => if effective(text, "check", shift) == "block" {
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
pub fn unavailable_text(text: &str, reason: &str) -> String {
    let names = files(text);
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
    use super::{effective, files, kinds};

    #[test]
    fn a_kind_is_named_by_its_catalog_key_at_any_depth() {
        assert_eq!(
            kinds("- Evidence: kind: ui kind:product/ui/screenshots kind: Bad kind: ../ui"),
            ["ui", "product/ui/screenshots"]
        );
    }

    #[test]
    fn a_command_in_backticks_is_no_file_to_wait_for() {
        assert_eq!(
            files("what `cargo test --locked` printed `run.txt`, and `before shot.png`"),
            ["run.txt", "before shot.png"]
        );
    }

    #[test]
    fn an_item_is_held_when_any_of_its_lines_asks_for_it() {
        let in_force = |text| effective(text, "check", &|_| "off".to_owned());
        assert_eq!(
            in_force("`a.txt` check: report\n`b.txt` check: block"),
            "block"
        );
        assert_eq!(
            in_force("a health check: passes\n`b.txt` check: block"),
            "block"
        );
        assert_eq!(in_force("`a.txt`"), "off");
    }
}
