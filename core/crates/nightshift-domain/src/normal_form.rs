//! One way to write each letter, Unicode's normal form C. A letter with an accent is one code
//! point or two, depending on the keyboard and on the file system that names it; both read as the
//! same letter, and Git and Linux keep them apart.

use std::collections::HashMap;
use std::sync::LazyLock;

/// The class of a mark that joins a consonant to the one after it, as in Devanagari.
const JOINING: u8 = 9;

/// The Korean syllables, each a lead, a vowel and maybe a tail counted from one start.
const SYLLABLES: u32 = 0xAC00;
const LEADS: u32 = 0x1100;
const LEAD_COUNT: u32 = 19;
const VOWELS: u32 = 0x1161;
const VOWEL_COUNT: u32 = 21;
/// The code point before the first tail: a syllable with no tail counts as this one.
const TAILS: u32 = 0x11A7;
const TAIL_COUNT: u32 = 28;

#[derive(Default)]
struct Table {
    parts: HashMap<char, Vec<char>>,
    whole: HashMap<(char, char), char>,
    class: HashMap<char, u8>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let point = |hex: &str| {
        u32::from_str_radix(hex, 16)
            .ok()
            .and_then(char::from_u32)
            .expect("a code point")
    };
    let mut table = Table::default();
    for row in include_str!("normal_form.tsv").lines() {
        if row.starts_with('#') {
            continue;
        }
        if let Some(marks) = row.strip_prefix('@') {
            let mut cells = marks.split('\t');
            let mut next = || cells.next().expect("three columns");
            let (first, last) = (point(next()), point(next()));
            let class = next().parse().expect("a class");
            table.class.extend((first..=last).map(|c| (c, class)));
            continue;
        }
        let (letter, parts) = row.split_once('\t').expect("a letter and its parts");
        let letter = point(letter);
        if let Some((first, second)) = parts.split_once('\t') {
            table.whole.insert((point(first), point(second)), letter);
        }
        table
            .parts
            .insert(letter, parts.split(['\t', ' ']).map(point).collect());
    }
    table
});

fn class(c: char) -> u8 {
    TABLE.class.get(&c).copied().unwrap_or_default()
}

/// Whether `c` joins the letter before it to the one after it.
#[must_use]
pub fn joins(c: char) -> bool {
    class(c) == JOINING
}

fn take_apart(c: char, out: &mut Vec<char>) {
    match TABLE.parts.get(&c) {
        Some(parts) => parts.iter().for_each(|part| take_apart(*part, out)),
        None => out.push(c),
    }
}

/// How far `c` stands after `first`, when it is one of the `count` from there.
fn nth(c: char, first: u32, count: u32) -> Option<u32> {
    u32::from(c).checked_sub(first).filter(|n| *n < count)
}

/// The one letter `first` and `second` are.
fn together(first: char, second: char) -> Option<char> {
    if let (Some(lead), Some(vowel)) = (
        nth(first, LEADS, LEAD_COUNT),
        nth(second, VOWELS, VOWEL_COUNT),
    ) {
        return char::from_u32(SYLLABLES + (lead * VOWEL_COUNT + vowel) * TAIL_COUNT);
    }
    let syllables = LEAD_COUNT * VOWEL_COUNT * TAIL_COUNT;
    if let (Some(syllable), Some(tail)) = (
        nth(first, SYLLABLES, syllables),
        nth(second, TAILS, TAIL_COUNT),
    ) {
        let open = syllable.is_multiple_of(TAIL_COUNT) && tail > 0;
        return open
            .then(|| char::from_u32(u32::from(first) + tail))
            .flatten();
    }
    TABLE.whole.get(&(first, second)).copied()
}

/// `text` with every letter written in its one way.
#[must_use]
pub fn composed(text: &str) -> String {
    if text.is_ascii() {
        return text.to_owned();
    }
    let mut apart = Vec::with_capacity(text.len());
    text.chars().for_each(|c| take_apart(c, &mut apart));
    for marks in apart.chunk_by_mut(|_, next| class(*next) > 0) {
        marks.sort_by_key(|c| class(*c));
    }
    let mut out: Vec<char> = Vec::with_capacity(apart.len());
    // Where the letter stands that the next mark may join, and the class of the mark between them.
    let mut letter: Option<usize> = None;
    let mut between: Option<u8> = None;
    for c in apart {
        let own = class(c);
        let joined = letter
            .filter(|_| between.is_none_or(|b| b < own))
            .and_then(|at| together(out[at], c).map(|whole| (at, whole)));
        if let Some((at, whole)) = joined {
            out[at] = whole;
            continue;
        }
        if own == 0 {
            letter = Some(out.len());
            between = None;
        } else {
            between = Some(own);
        }
        out.push(c);
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::composed;

    #[test]
    fn a_letter_is_written_in_one_way_however_it_was_typed() {
        for (typed, one) in [
            ("cafe\u{301}", "caf\u{e9}"),
            // Two marks in either order, and one letter whose first mark is already on it.
            ("o\u{302}\u{323}", "\u{1ed9}"),
            ("\u{f4}\u{323}", "\u{1ed9}"),
            ("\u{438}\u{306}", "\u{439}"),
            ("\u{30cf}\u{3099}", "\u{30d0}"),
            ("\u{627}\u{653}", "\u{622}"),
            // A Devanagari letter whose dot stays a mark of its own.
            ("\u{958}", "\u{915}\u{93c}"),
            ("\u{1112}\u{1161}\u{11ab}", "\u{d55c}"),
            ("\u{d558}\u{11ab}", "\u{d55c}"),
            ("\u{f9b4}", "\u{9818}"),
        ] {
            assert_eq!(composed(typed), one, "{typed}");
            assert_eq!(composed(one), one, "{one}");
        }
    }
}
