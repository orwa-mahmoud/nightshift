//! How records are named after items: a slug of the title, the item's written number, the words
//! after it, and a receipt's base name.

use std::sync::LazyLock;

use regex::Regex;

/// Lowercase ASCII letters and digits, every other byte a hyphen, runs collapsed, ends trimmed,
/// at most 60 characters.
#[must_use]
pub fn slug(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    for b in text.bytes() {
        let c = b.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            s.push(char::from(c));
        } else if !s.ends_with('-') {
            s.push('-');
        }
    }
    let mut s = s.trim_matches('-').to_owned();
    if s.len() > 60 {
        s.truncate(60);
        while s.ends_with('-') {
            s.pop();
        }
    }
    s
}

/// The item number as written: leading digits, or letters then digits such as `P03`.
#[must_use]
pub fn number(label: &str) -> String {
    let digits = label.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 {
        return label[..digits].to_owned();
    }
    let letters = label.bytes().take_while(u8::is_ascii_alphabetic).count();
    let numbers = label[letters..]
        .bytes()
        .take_while(u8::is_ascii_digit)
        .count();
    if letters > 0 && numbers > 0 {
        return label[..letters + numbers].to_owned();
    }
    String::new()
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
