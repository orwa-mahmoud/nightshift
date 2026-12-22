//! How records are named after items: a slug of the title, the item's written number, the words
//! after it, and a receipt's base name. Titles of every script are named by the same rule.

use std::sync::LazyLock;

use regex::Regex;

use crate::normal_form;

/// The most characters a name made from a title has, and the most bytes. A file system takes 255
/// bytes, and a date, a number, an id and a file's type stand beside the title's words.
const NAME_MAX: usize = 60;
const BRANCH_MAX: usize = 40;
const NAME_BYTES: usize = 180;

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("compiles")
}

/// What no screen draws: joiners, direction marks, soft hyphens.
static INVISIBLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\p{Default_Ignorable_Code_Point}+"));
/// A run of letters and digits, each with the marks written on it.
static WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\p{L}\p{N}][\p{L}\p{N}\p{Mn}\p{Mc}]*"));
/// What belongs to the letter before it: its marks, and the Thai and Lao vowel drawn over it.
static ATTACHED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[\p{M}\x{E33}\x{EB3}]"));
/// The scripts whose words are written with no space between them.
static UNSPACED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^[\p{Han}\p{Hiragana}\p{Katakana}\p{Thai}\p{Lao}\p{Khmer}\p{Myanmar}]")
});

/// A non-joiner a reader sees: after a letter that joins the next one, which it keeps apart, as in
/// Persian and the scripts of India. The Arabic letters taken out never join the next one.
static PARTED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"([[\p{Arabic}--[\x{621}-\x{625}\x{627}\x{629}\x{62F}-\x{632}\x{648}\x{671}-\x{673}",
        r"\x{675}-\x{677}\x{688}-\x{699}\x{6C0}\x{6C3}-\x{6CB}\x{6CD}\x{6CF}\x{6D2}\x{6D3}\x{6D5}",
        r"\x{6EE}\x{6EF}]]\p{Syriac}\p{Mongolian}\p{Devanagari}\p{Bengali}\p{Gurmukhi}\p{Gujarati}",
        r"\p{Oriya}\p{Tamil}\p{Telugu}\p{Kannada}\p{Malayalam}\p{Sinhala}])\x{200C}+",
    ))
});
/// Stands where two letters are kept apart: a code point no text holds.
const APART: char = '\u{FDD0}';

/// `text` in small letters, each written in its one way, with nothing in it that cannot be seen.
fn plain(text: &str) -> String {
    normal_form::composed(&INVISIBLE.replace_all(text, "").to_lowercase())
}

/// Whether two titles read alike: the same signs, whatever their case, the space between their
/// words and the way their accents were typed.
#[must_use]
pub fn same_title(a: &str, b: &str) -> bool {
    let seen = |title: &str| plain(&PARTED.replace_all(title, format!("${{1}}{APART}")));
    seen(a).split_whitespace().eq(seen(b).split_whitespace())
}

fn hyphenated<'t>(words: impl Iterator<Item = regex::Match<'t>>) -> String {
    words.map(|w| w.as_str()).collect::<Vec<_>>().join("-")
}

/// Whether a cut at `at` would part a letter from what is written on it or joined to it.
fn inside_a_letter(name: &str, at: usize) -> bool {
    let (before, after) = name.split_at(at);
    ATTACHED.is_match(after)
        || !after.starts_with('-') && before.chars().next_back().is_some_and(normal_form::joins)
}

/// Whether one word ends and another begins at `at`.
fn between_words(name: &str, at: usize) -> bool {
    let (before, after) = name.split_at(at);
    let last = before.char_indices().next_back().map_or(0, |(i, _)| i);
    after.starts_with('-') || UNSPACED.is_match(after) || UNSPACED.is_match(&before[last..])
}

/// The words of `title` with hyphens between, cut to `most` characters where `good` allows it,
/// else at the last whole letter.
fn named(title: &str, most: usize, good: impl Fn(&str, usize) -> bool) -> String {
    let mut name = hyphenated(WORD.find_iter(&plain(title)));
    let most = name
        .char_indices()
        .nth(most)
        .map_or(name.len(), |(i, _)| i)
        .min(NAME_BYTES);
    if most < name.len() {
        let most = name.floor_char_boundary(most);
        let places = || {
            (1..=most)
                .rev()
                .filter(|at| name.is_char_boundary(*at) && !inside_a_letter(&name, *at))
        };
        let at = places().find(|at| good(&name, *at)).or(places().next());
        name.truncate(at.unwrap_or(most));
        name.truncate(name.trim_end_matches('-').len());
    }
    name
}

/// The words of a title as the key it is compared and found by: letters and digits with hyphens
/// between, at most 60 characters, the last word cut where they end.
#[must_use]
pub fn slug(text: &str) -> String {
    named(text, NAME_MAX, |_, _| true)
}

/// The words of a title as a person reads them in the name of a folder or a file: as `slug`, with
/// no word cut short. What is found by its key alone, a waiting plan's folder, takes `slug`.
#[must_use]
pub fn short_name(title: &str) -> String {
    // A first word longer than a name can be is the only one that is cut.
    named(title, NAME_MAX, between_words)
}

/// The words of a title in the name of a Git branch.
#[must_use]
pub fn branch_words(title: &str) -> String {
    named(title, BRANCH_MAX, |_, _| true)
}

static ASCII_WORD: LazyLock<Regex> = LazyLock::new(|| pattern("[a-z0-9]+"));

/// The key releases up to 0.62 gave a title: its English letters and digits alone. Records on
/// disk still carry such names.
#[must_use]
pub fn ascii_slug(text: &str) -> String {
    let mut s = hyphenated(ASCII_WORD.find_iter(&text.to_ascii_lowercase()));
    s.truncate(NAME_MAX);
    s.truncate(s.trim_end_matches('-').len());
    s
}

/// The keys a title is found by on disk: the one it gives, and the one earlier releases gave it.
#[must_use]
pub fn keys(title: &str) -> Vec<String> {
    let mut keys = vec![slug(title), ascii_slug(title)];
    keys.dedup();
    keys.retain(|k| !k.is_empty());
    keys
}

static DEVICE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(con|prn|aux|nul|(com|lpt)[1-9¹²³])$"));

/// Whether Windows keeps `name` for a device, so no folder there can have it.
#[must_use]
pub fn is_device(name: &str) -> bool {
    DEVICE.is_match(name)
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
    basename(label, slug)
}

/// The base names a receipt named by its label is found by, as [`keys`] finds a title.
#[must_use]
pub fn receipt_basenames(label: &str) -> [String; 2] {
    [receipt_basename(label), basename(label, ascii_slug)]
}

fn basename(label: &str, slug: fn(&str) -> String) -> String {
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
    use super::{ascii_slug, same_title, short_name, slug, NAME_BYTES};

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

    #[test]
    fn a_title_of_any_script_gives_a_name() {
        for (title, name) in [
            ("خطة إصلاح تسجيل الدخول", "خطة-إصلاح-تسجيل-الدخول"),
            ("План 2: Вход", "план-2-вход"),
            ("लॉगिन पृष्ठ ठीक करें", "लॉगिन-पृष्ठ-ठीक-करें"),
            ("ログイン画面を直す", "ログイン画面を直す"),
            ("修复登录页面。", "修复登录页面"),
            ("Café menu", "café-menu"),
            // Typed as a letter and an accent, with a direction mark and a joiner in it.
            ("\u{200f}Cafe\u{301} me\u{200d}nu", "café-menu"),
            ("\u{202e}../..", ""),
        ] {
            assert_eq!(slug(title), name);
            assert_eq!(short_name(title), name);
        }
        assert_eq!(ascii_slug("Café menu"), "caf-menu");
        assert_eq!(ascii_slug("План 2"), "2");
    }

    #[test]
    fn a_name_is_cut_inside_no_letter_and_fits_a_file_system() {
        // Every third character joins the letters around it, so the sixtieth is no place to cut.
        let joined = format!("ab{}", "क्ष".repeat(30));
        assert_eq!(slug(&joined), format!("ab{}", "क्ष".repeat(19)));
        assert_eq!(short_name(&joined), slug(&joined));
        let marked = format!("{}ab", "e\u{332}".repeat(31));
        assert_eq!(slug(&marked), "e\u{332}".repeat(30));
        assert_eq!(slug(&"𞤀𞤣".repeat(40)).len(), NAME_BYTES);
        assert_eq!(short_name(&"𞤀𞤣".repeat(40)).len(), NAME_BYTES);
        assert_eq!(
            short_name(&format!("修复，{}", "登录".repeat(40))),
            format!("修复-{}", "登录".repeat(28) + "登")
        );
        assert_ne!(slug(&format!("a{}", "\u{301}".repeat(200))), "");
    }

    #[test]
    fn titles_are_the_same_only_when_they_read_alike() {
        assert!(same_title("Cafe\u{301}  Menu", "café menu"));
        assert!(!same_title("План 2", "Задача 2"));
        assert!(!same_title("C# work", "C work"));
        // The non-joiner a Persian reader sees between two letters, and one that changes nothing.
        assert!(!same_title("می\u{200c}خواهم", "میخواهم"));
        assert!(same_title("کار\u{200c}ها", "کارها"));
        assert!(same_title("Night\u{200c}shift", "Nightshift"));
    }
}
