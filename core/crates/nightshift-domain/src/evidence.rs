//! What an item's evidence text asks for: named files, catalog kinds, and how the check, the
//! owner's review and an unavailable file are handled, each falling back to the shift's setting.

use std::ops::Range;

/// The name of a catalog kind on an Evidence line.
const KIND: &str = "kind";

/// Byte ranges of the words in `text`, split as [`str::split_whitespace`] splits them.
fn word_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices() {
        if c.is_whitespace() {
            if let Some(from) = start.take() {
                spans.push(from..at);
            }
        } else if start.is_none() {
            start = Some(at);
        }
    }
    if let Some(from) = start {
        spans.push(from..text.len());
    }
    spans
}

/// Every value the text gives `key:`, in order: the word after `key:`, or the rest of a
/// `key:value` word.
fn values<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    let spans = word_spans(text);
    let tag = format!("{key}:");
    spans
        .iter()
        .enumerate()
        .filter_map(|(i, span)| {
            let word = &text[span.start..span.end];
            match word.strip_prefix(tag.as_str())? {
                "" => spans.get(i + 1).map(|next| &text[next.start..next.end]),
                value => Some(value),
            }
        })
        .collect()
}

/// One catalog `kind:` the [`kinds`] reader takes: its key, and the bytes of the tag and the key.
struct KindTag<'a> {
    key: &'a str,
    range: Range<usize>,
}

/// Every catalog `kind:` in `text`, in order, with the bytes each tag takes.
fn kind_tags(text: &str) -> Vec<KindTag<'_>> {
    let spans = word_spans(text);
    let tag = format!("{KIND}:");
    let mut out = Vec::new();
    let mut i = 0;
    while i < spans.len() {
        let word = &text[spans[i].start..spans[i].end];
        if let Some(rest) = word.strip_prefix(tag.as_str()) {
            let taken = if rest.is_empty() {
                spans
                    .get(i + 1)
                    .map(|next| (&text[next.start..next.end], next.end, 2))
            } else {
                Some((rest, spans[i].end, 1))
            };
            if let Some((key, end, step)) = taken {
                if crate::catalog::key_valid(key) {
                    out.push(KindTag {
                        key,
                        range: spans[i].start..end,
                    });
                    i += step;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// The catalog kinds the text names with `kind:`, each a catalog key, once and in order.
#[must_use]
pub fn kinds(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in kind_tags(text) {
        if !out.iter().any(|k| k == tag.key) {
            out.push(tag.key.to_owned());
        }
    }
    out
}

/// What an Evidence line holds: catalog kinds, and the words beside them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shows {
    pub kinds: Vec<String>,
    pub words: String,
}

/// The Evidence `text` by its parts, using [`kinds`] for the catalog keys.
#[must_use]
pub fn shows(text: &str) -> Shows {
    Shows {
        kinds: kinds(text),
        words: without_kind_tags(text),
    }
}

/// The words of `shows`, then each kind as `kind: <key>`. The words keep the spacing and the
/// blank lines they hold.
#[must_use]
pub fn shows_words(shows: &Shows) -> String {
    let mut parts = Vec::new();
    let words = shows.words.trim();
    if !words.is_empty() {
        parts.push(words.to_owned());
    }
    let mut seen = Vec::new();
    for key in &shows.kinds {
        if crate::catalog::key_valid(key) && !seen.iter().any(|k| k == key) {
            seen.push(key.clone());
            parts.push(format!("{KIND}: {key}"));
        }
    }
    parts.join(" ")
}

/// The Evidence text for `now`. When `said` already holds the same words, those words stay as
/// [`shows`] reads them from `said`, and the kinds of `now` are written after them.
#[must_use]
pub fn shows_kept(said: Option<&str>, now: &Shows) -> String {
    if let Some(said) = said {
        let held = shows(said);
        if held.words.trim() == now.words.trim() {
            return shows_words(&Shows {
                kinds: now.kinds.clone(),
                words: held.words,
            });
        }
    }
    shows_words(now)
}

/// `text` without every catalog `kind:` the [`kinds`] reader takes. Bytes outside those tags stay,
/// except the one space that joined a tag to its neighbour.
fn without_kind_tags(text: &str) -> String {
    let tags = kind_tags(text);
    if tags.is_empty() {
        return text.to_owned();
    }
    let mut cuts: Vec<Range<usize>> = Vec::new();
    for tag in tags {
        let mut start = tag.range.start;
        let mut end = tag.range.end;
        let prev = cuts.last().map_or(0, |cut| cut.end);
        if let Some((at, _)) = text[prev..start]
            .char_indices()
            .next_back()
            .filter(|(_, c)| c.is_whitespace())
        {
            start = prev + at;
        } else if let Some(c) = text[end..].chars().next().filter(|c| c.is_whitespace()) {
            end += c.len_utf8();
        }
        cuts.push(start..end);
    }
    let mut out = String::new();
    let mut at = 0;
    for cut in cuts {
        out.push_str(&text[at..cut.start]);
        at = cut.end;
    }
    out.push_str(&text[at..]);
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
    use super::{effective, files, kinds, shows, shows_kept, shows_words, Shows};

    #[test]
    fn a_kind_is_named_by_its_catalog_key_at_any_depth() {
        assert_eq!(
            kinds("- Evidence: kind: ui kind:product/ui/screenshots kind: Bad kind: ../ui"),
            ["ui", "product/ui/screenshots"]
        );
    }

    #[test]
    fn an_evidence_line_reads_as_its_kinds_and_the_words_beside_them() {
        let line = "`a.png` kind: ui check: block kind: docs";
        assert_eq!(
            shows(line),
            Shows {
                kinds: vec!["ui".into(), "docs".into()],
                words: "`a.png` check: block".into(),
            }
        );
        assert_eq!(
            shows_words(&shows(line)),
            "`a.png` check: block kind: ui kind: docs"
        );
        assert_eq!(shows_words(&Shows::default()), "");
    }

    #[test]
    fn handwritten_evidence_keeps_its_spacing_and_blank_lines_beside_kinds() {
        let spaced = "see  the  lamp";
        assert_eq!(shows(spaced).words, spaced);
        assert_eq!(
            shows_words(&Shows {
                kinds: vec!["product/ui/screenshots".into()],
                words: spaced.into(),
            }),
            "see  the  lamp kind: product/ui/screenshots"
        );
        let blank = "first line\n\nsecond line";
        assert_eq!(shows(blank).words, blank);
        assert_eq!(
            shows("see  the  lamp kind: ui"),
            Shows {
                kinds: vec!["ui".into()],
                words: "see  the  lamp".into(),
            }
        );
        assert_eq!(shows("kind: ui see  the  lamp").words, "see  the  lamp");
        assert_eq!(
            shows_kept(
                Some(spaced),
                &Shows {
                    kinds: vec!["ui".into()],
                    words: spaced.into(),
                }
            ),
            "see  the  lamp kind: ui"
        );
        assert_eq!(
            shows_kept(
                Some("see  the  lamp kind: ui"),
                &Shows {
                    kinds: vec!["docs".into()],
                    words: "see  the  lamp".into(),
                }
            ),
            "see  the  lamp kind: docs"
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
