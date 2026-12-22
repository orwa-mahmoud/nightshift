//! How records are named after items: a slug of the title, the item's written number, the words
//! after it, and a receipt's base name.

use std::sync::LazyLock;

use regex::Regex;

/// The most characters a name made from a title has.
const NAME_MAX: usize = 60;

/// Lowercase ASCII letters and digits, every other byte a hyphen, runs collapsed, ends trimmed.
fn hyphenated(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    for b in text.bytes() {
        let c = b.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            s.push(char::from(c));
        } else if !s.ends_with('-') {
            s.push('-');
        }
    }
    s.trim_matches('-').to_owned()
}

/// The words of a title as the key it is compared and found by: letters and digits with hyphens
/// between, at most 60 characters, the last word cut where they end.
#[must_use]
pub fn slug(text: &str) -> String {
    let mut s = hyphenated(text);
    s.truncate(NAME_MAX);
    s.truncate(s.trim_end_matches('-').len());
    s
}

/// The words of a title as a person reads them in the name of a folder or a file: as `slug`, with
/// no word cut short. What is found by its key alone, a waiting plan's folder, takes `slug`.
#[must_use]
pub fn short_name(title: &str) -> String {
    let mut s = hyphenated(title);
    if s.as_bytes().get(NAME_MAX).is_some_and(|next| *next != b'-') {
        // A first word longer than a name can be is the only one that is cut.
        s.truncate(s[..NAME_MAX].rfind('-').unwrap_or(NAME_MAX));
    }
    s.truncate(NAME_MAX);
    s
}

/// The item number as written: leading digits, or letters then digits such as `P03`.
#[must_use]
pub fn number(label: &str) -> String {
    crate::punch::item_number(label).to_owned()
}

static NUMBERED: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        Regex::new(r"^[0-9]+[.):][[:space:]]*").expect("compiles"),
        Regex::new(r"^[0-9]+[[:space:]]*(—|–)[[:space:]]*").expect("compiles"),
        Regex::new(r"^[0-9]+[[:space:]]+-[[:space:]]+").expect("compiles"),
    ]
});
static CODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z]+[0-9]+[[:space:]]+").expect("compiles"));

/// The words after the written number.
#[must_use]
pub fn title(label: &str) -> String {
    let mut t = label;
    for re in NUMBERED.iter() {
        if let Some(m) = re.find(t) {
            t = &t[m.end()..];
            break;
        }
    }
    if let Some(m) = CODE.find(t) {
        t = &t[m.end()..];
    }
    t.to_owned()
}

static LEFTOVER_BOX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^- \[[xX -]\][[:space:]]*").expect("compiles"));

/// A receipt's base name: `NN-slug`, the number alone, or the slug alone.
#[must_use]
pub fn receipt_basename(label: &str) -> String {
    let label = LEFTOVER_BOX.replace(label, "");
    let label = label.strip_prefix("**").unwrap_or(&label);
    let label = label.strip_suffix("**").unwrap_or(label);
    let nn = number(label);
    let t = Some(title(label))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| label.to_owned());
    if !nn.is_empty() && t == label {
        return nn;
    }
    let s = slug(&t);
    match (nn.is_empty(), s.is_empty()) {
        (false, false) => format!("{nn}-{s}"),
        (true, false) => s,
        _ => slug(label),
    }
}

/// Whether a file is a kept original, `*.original.md`: the copy a rewrite leaves of what the owner
/// wrote, never itself a record.
#[must_use]
pub fn is_kept_original(path: &str) -> bool {
    let path = std::path::Path::new(path);
    path.extension().is_some_and(|e| e == "md")
        && path.file_stem().is_some_and(|s| {
            std::path::Path::new(s)
                .extension()
                .is_some_and(|e| e == "original")
        })
}

#[cfg(test)]
mod tests {
    use super::{short_name, slug};

    #[test]
    fn a_long_title_gives_a_name_of_whole_words() {
        let title = "Put archive, history cleanup and decision reading right for everybody";
        assert_eq!(
            short_name(title),
            "put-archive-history-cleanup-and-decision-reading-right-for"
        );
        assert_eq!(
            slug(title),
            "put-archive-history-cleanup-and-decision-reading-right-for-e"
        );
        let ends_on_a_word = format!("{} and more", "a".repeat(60));
        assert_eq!(short_name(&ends_on_a_word), "a".repeat(60));
        assert_eq!(short_name(&"b".repeat(70)), "b".repeat(60));
        assert_eq!(short_name(" Night shift! "), "night-shift");
    }
}
