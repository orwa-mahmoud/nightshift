//! What an owner's message says about one change of an armed shift: whether it states that change
//! itself, and whether it answers a question about it with a yes.
//!
//! Only plain wording counts. A message states a change when one of its sentences is made of nothing
//! but known words (`owner_words.tsv`) and says exactly the change, and nothing in the message takes
//! it back, limits it or says something else about the same thing. A word that is not known, a
//! condition, a question or quoted text leaves the sentence unread, and the change is then put to the
//! owner as a question: a wording this cannot read costs one answer, never a wrong change.

use std::sync::LazyLock;

use crate::owner_request::{Change, Later};

/// The words, as data: `meaning<TAB>phrase|phrase`.
const TABLE: &str = include_str!("owner_words.tsv");

/// What a word or a phrase of a message means for a change.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Word {
    Allow,
    Deny,
    Set,
    Unset,
    Category(&'static str),
    /// The name of the rule being changed.
    Rule,
    /// The value it is being given, or the moment the shift is extended to, as the command has it.
    Value,
    More,
    Until,
    To,
    Number(i64),
    /// One hour, or the unit after a number.
    Hour,
    Hours,
    TwoHours,
    Clock(u32, u32),
    Am,
    Pm,
    Tomorrow,
    Shift,
    Project,
    Ask,
    Yes,
    Fine,
    No,
    Not,
    And,
    Filler,
    /// The end of a clause.
    End,
    Question,
    /// What follows is listed, quoted or pasted, not said.
    Introduces,
    Quote,
    Unread,
}

fn meaning(name: &'static str) -> Option<Word> {
    Some(match name {
        "allow" => Word::Allow,
        "deny" => Word::Deny,
        "set" => Word::Set,
        "unset" => Word::Unset,
        "more" => Word::More,
        "until" => Word::Until,
        "to" => Word::To,
        "hour" => Word::Hour,
        "hours" => Word::Hours,
        "two-hours" => Word::TwoHours,
        "noon" => Word::Clock(12, 0),
        "midnight" => Word::Clock(0, 0),
        "am" => Word::Am,
        "pm" => Word::Pm,
        "tomorrow" => Word::Tomorrow,
        "shift" => Word::Shift,
        "project" => Word::Project,
        "ask" => Word::Ask,
        "yes" => Word::Yes,
        "fine" => Word::Fine,
        "no" => Word::No,
        "not" => Word::Not,
        "and" => Word::And,
        "filler" => Word::Filler,
        other => match other.split_once(':')? {
            ("category", of) => Word::Category(of),
            ("number", n) => Word::Number(n.parse().ok()?),
            _ => return None,
        },
    })
}

type Phrase = (Vec<char>, Word);

/// The longest phrase first, so the first that fits at a place is the one read there.
fn longest_first(mut phrases: Vec<Phrase>) -> Vec<Phrase> {
    phrases.sort_by_key(|(text, _)| std::cmp::Reverse(text.len()));
    phrases
}

static PHRASES: LazyLock<Vec<Phrase>> = LazyLock::new(|| {
    let rows = TABLE
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'));
    longest_first(
        rows.filter_map(|(name, phrases)| Some((meaning(name)?, phrases)))
            .flat_map(|(word, phrases)| phrases.split('|').map(move |p| (plain(p), word.clone())))
            .collect(),
    )
});

/// `text` with the differences that change no word taken out: case, the marks and letter forms
/// Arabic writers leave out, the digits of other scripts, invisible characters, repeated blanks.
fn plain(text: &str) -> Vec<char> {
    let mut out: Vec<char> = Vec::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        let c = match c {
            '\u{0640}'
            | '\u{064b}'..='\u{0652}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2060}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
            | '\u{fe0f}'
            | '\u{093c}' => continue,
            'أ' | 'إ' | 'آ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            'ё' => 'е',
            '’' | '‘' => '\'',
            'ँ' => 'ं',
            '٠'..='٩' => digit(c, '٠'),
            '०'..='९' => digit(c, '०'),
            '０'..='９' => digit(c, '０'),
            '\n' => '\n',
            c if c.is_whitespace() => ' ',
            c => c,
        };
        if c == ' ' && out.last().is_none_or(|l| l.is_whitespace()) {
            continue;
        }
        out.push(c);
    }
    out
}

fn digit(c: char, zero: char) -> char {
    char::from_digit(u32::from(c) - u32::from(zero), 10).unwrap_or(c)
}

/// Whether `c` belongs to a script written without blanks between its words.
fn unspaced(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

/// Whether `c` is part of a word. The signs of Devanagari are, its full stops are not.
fn letter(c: char) -> bool {
    c.is_alphanumeric()
        || (matches!(c, '\u{0900}'..='\u{097f}') && !matches!(c, '\u{0964}' | '\u{0965}'))
}

/// Whether a word that ends just before `end` ends there, and is not the start of a longer one.
fn ends_word(text: &[char], end: usize) -> bool {
    match (text.get(end - 1), text.get(end)) {
        (Some(&last), Some(&next)) => {
            !letter(last) || !letter(next) || unspaced(last) || unspaced(next)
        }
        _ => true,
    }
}

fn phrase_at(text: &[char], at: usize, phrases: &[Phrase]) -> Option<(usize, Word)> {
    phrases
        .iter()
        .find(|(p, _)| !p.is_empty() && text[at..].starts_with(p) && ends_word(text, at + p.len()))
        .map(|(p, word)| (p.len(), word.clone()))
}

/// The number at the start of `text`, or the time of day written with its minutes.
fn number_at(text: &[char]) -> Option<(usize, Word)> {
    let run = |from: usize| {
        text[from..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count()
    };
    let read = |from: usize, len: usize| text[from..from + len].iter().collect::<String>();
    let len = run(0);
    let whole: i64 = read(0, len).parse().ok()?;
    if text.get(len) == Some(&':') && run(len + 1) == 2 && len <= 2 {
        let minutes = read(len + 1, 2).parse().ok().filter(|m| *m < 60)?;
        let hour = u32::try_from(whole).ok().filter(|h| *h < 24)?;
        return Some((len + 3, Word::Clock(hour, minutes)));
    }
    // A part of a number is not the number: 1.5 hours, 2,000.
    let more = text.get(len).is_some_and(|c| matches!(c, '.' | ','))
        && text.get(len + 1).is_some_and(char::is_ascii_digit);
    Some((
        len,
        if more {
            Word::Unread
        } else {
            Word::Number(whole)
        },
    ))
}

/// What a sign that is no part of a word means.
fn sign(c: char) -> Option<Word> {
    Some(match c {
        '?' | '？' | '؟' => Word::Question,
        '.' | ',' | ';' | '!' | '\n' | '。' | '、' | '，' | '；' | '！' | '،' | '؛' | '।' | '…'
        | '—' | '–' | '-' => Word::End,
        ':' | '：' | '<' | '>' | '|' | '{' | '[' | '`' => Word::Introduces,
        '"' | '\'' | '“' | '”' | '«' | '»' | '「' | '」' => Word::Quote,
        ' ' => return None,
        _ => Word::Unread,
    })
}

/// The words of `message`, each with what it means; `named` holds the phrases of this change alone.
fn read(message: &str, named: &[Phrase]) -> Vec<Word> {
    let text = plain(message);
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let found = phrase_at(&text, at, named)
            .or_else(|| phrase_at(&text, at, &PHRASES))
            .or_else(|| number_at(&text[at..]));
        if let Some((len, word)) = found {
            out.push(word);
            at += len;
            continue;
        }
        let c = text[at];
        // Arabic writes its "and" as part of the next word.
        let joined = c == 'و'
            && text.get(at + 1).is_some_and(|n| letter(*n))
            && phrase_at(&text, at + 1, named)
                .or_else(|| phrase_at(&text, at + 1, &PHRASES))
                .is_some();
        if joined {
            out.push(Word::And);
            at += 1;
            continue;
        }
        if letter(c) {
            out.push(Word::Unread);
            at += if unspaced(c) {
                1
            } else {
                text[at..]
                    .iter()
                    .take_while(|c| letter(**c) && !unspaced(**c))
                    .count()
            };
            continue;
        }
        // A code block or an inline piece of code is shown, except around one name.
        if c == '`' && text.get(at + 1) != Some(&'`') {
            out.push(Word::Quote);
        } else {
            out.extend(sign(c));
        }
        at += 1;
    }
    out
}

/// The shift a change is for, as its conversation knows it, and the clock the change is read by.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    /// The name of the shift being changed.
    pub shift: String,
    /// The change is for the only armed shift, or the one this conversation works.
    pub expected: bool,
    /// The names of the other armed shifts.
    pub others: Vec<String>,
    /// The moment a shift is extended to, as a day from the message's and a time of that day.
    pub until: Option<Moment>,
}

/// A moment seen from the day a message was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// Whole days after the message's own day.
    pub days: i64,
    pub hour: u32,
    pub minute: u32,
    /// The moment is within a day of the message.
    pub soon: bool,
}

/// The phrases that name `change` and its shift.
fn named(change: &Change, place: &Place) -> Vec<Phrase> {
    let mut out = Vec::new();
    let mut add = |text: &str, word: Word| {
        if !text.trim().is_empty() {
            out.push((plain(text.trim()), word));
        }
    };
    add(&place.shift, Word::Shift);
    match change {
        Change::Extend { later, .. } => {
            if let Later::Until { typed, .. } = later {
                add(typed, Word::Value);
            }
        }
        Change::Rule { rule, value, .. } => {
            add(rule, Word::Rule);
            add(rule.trim_end_matches(".policy"), Word::Rule);
            let last = rule.rsplit('.').next().unwrap_or(rule);
            if last.contains(char::is_uppercase) {
                add(last, Word::Rule);
                add(&split_name(last), Word::Rule);
            }
            // The words that switch a rule on and off are read as such.
            if let Some(value) = value.as_deref().filter(|v| switched(v).is_none()) {
                add(value, Word::Value);
            }
        }
    }
    longest_first(out)
}

/// A camel-case name as words: `stallMax` is `stall max`.
fn split_name(name: &str) -> String {
    name.chars().fold(String::new(), |mut out, c| {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.push(c);
        out
    })
}

/// Whether a rule's value is one that a word for allowing or denying names.
fn switched(value: &str) -> Option<bool> {
    match value {
        "allow" | "true" | "on" => Some(true),
        "deny" | "false" | "off" => Some(false),
        _ => None,
    }
}

/// The clauses of `words`, each with whether it is a question; those after a sign that introduces
/// quoted text are left out, and so is the sentence that introduces it.
fn clauses(words: &[Word]) -> Vec<(Vec<Word>, bool)> {
    let mut out = vec![(Vec::new(), false)];
    for (i, word) in words.iter().enumerate() {
        let last = out.last_mut().expect("a clause is open");
        match word {
            Word::End | Word::And => out.push((Vec::new(), false)),
            Word::Question => {
                last.1 = true;
                out.push((Vec::new(), false));
            }
            // `stallMax: 4` names a rule and its value.
            Word::Introduces if i > 0 && words[i - 1] == Word::Rule => {}
            Word::Introduces => {
                out.pop();
                break;
            }
            word => last.0.push(word.clone()),
        }
    }
    for (words, _) in &mut out {
        unquote(words);
    }
    out.retain(|(words, _)| !words.is_empty());
    out
}

/// Takes the quotes off a name that stands alone in them.
fn unquote(words: &mut Vec<Word>) {
    let mut at = 0;
    while at + 2 < words.len() {
        let name = matches!(
            words[at + 1],
            Word::Rule | Word::Value | Word::Category(_) | Word::Shift
        );
        if words[at] == Word::Quote && name && words[at + 2] == Word::Quote {
            words.remove(at + 2);
            words.remove(at);
        }
        at += 1;
    }
}

/// What one clause says of the change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Says {
    /// Exactly the change.
    This,
    /// Something else of the same thing.
    Another,
    /// Nothing of it.
    Nothing,
}

/// The words that say nothing about a change by themselves.
fn idle(word: &Word) -> bool {
    matches!(
        word,
        Word::Filler | Word::Shift | Word::Project | Word::Ask | Word::Yes | Word::Fine
    )
}

/// Whether a switch in `words`, or the one carried from the clause before, is on; `None` for none
/// or both.
fn switch(words: &[Word], carried: Option<bool>) -> Option<bool> {
    let has = |w: &Word| words.contains(w);
    match (has(&Word::Allow), has(&Word::Deny)) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        (false, false) => carried,
        (true, true) => None,
    }
}

fn rule_clause(words: &[Word], rule: &str, value: Option<&str>, carried: Option<bool>) -> Says {
    let category = rule
        .strip_prefix("elevation.")
        .and_then(|r| r.strip_suffix(".policy"));
    let mut names = words.contains(&Word::Rule);
    for word in words {
        match word {
            Word::Category(of) => names |= Some(*of) == category,
            Word::Rule
            | Word::Allow
            | Word::Deny
            | Word::Set
            | Word::Unset
            | Word::Value
            | Word::To => {}
            word if idle(word) => {}
            _ => return Says::Nothing,
        }
    }
    if !names {
        return Says::Nothing;
    }
    let said = match value {
        None => words.contains(&Word::Unset),
        Some(value) => match switched(value) {
            Some(on) => match switch(words, carried) {
                Some(said) => said == on,
                None => return Says::Nothing,
            },
            None => words.contains(&Word::Rule) && words.contains(&Word::Value),
        },
    };
    if said {
        Says::This
    } else {
        Says::Another
    }
}

/// The hours a clause adds: a number of them beside a word for adding or lasting longer.
fn hours_added(words: &[Word]) -> Option<i64> {
    if !words.contains(&Word::More) || words.contains(&Word::Until) {
        return None;
    }
    let mut numbers = words.iter().filter_map(|w| match w {
        Word::Number(n) => Some(*n),
        Word::TwoHours => Some(2),
        _ => None,
    });
    let first = numbers.next();
    if numbers.next().is_some() {
        return None;
    }
    let unit = |w: &Word| matches!(w, Word::Hour | Word::Hours | Word::TwoHours);
    words.iter().any(unit).then_some(())?;
    first.or_else(|| words.contains(&Word::Hour).then_some(1))
}

/// Whether a clause names the time of day `until` is.
fn names_moment(words: &[Word], until: &Moment) -> Option<bool> {
    let toward =
        words.contains(&Word::Until) || (words.contains(&Word::More) && words.contains(&Word::To));
    if !toward {
        return None;
    }
    let mut times = words.iter().filter_map(|w| match w {
        Word::Number(n) => u32::try_from(*n).ok().map(|h| (h, 0, true)),
        Word::Clock(h, m) => Some((*h, *m, *h != 0 && *h != 12)),
        _ => None,
    });
    let (hour, minute, either_half) = times.next()?;
    if times.next().is_some() {
        return None;
    }
    let (am, pm) = (words.contains(&Word::Am), words.contains(&Word::Pm));
    let hour_fits = match (am, pm) {
        (true, false) => hour % 12 == until.hour && hour <= 12,
        (false, true) => until.hour == if hour > 12 { hour } else { hour % 12 + 12 },
        (false, false) => {
            hour % 24 == until.hour || (either_half && hour < 12 && hour + 12 == until.hour)
        }
        (true, true) => false,
    };
    let day_fits = if words.contains(&Word::Tomorrow) {
        until.days == 1
    } else {
        until.soon
    };
    Some(hour_fits && minute == until.minute && day_fits)
}

fn length_clause(words: &[Word], later: &Later, place: &Place) -> Says {
    let known = words.iter().all(|w| {
        idle(w)
            || matches!(
                w,
                Word::More
                    | Word::Until
                    | Word::To
                    | Word::Number(_)
                    | Word::Hour
                    | Word::Hours
                    | Word::TwoHours
                    | Word::Clock(..)
                    | Word::Am
                    | Word::Pm
                    | Word::Tomorrow
                    | Word::Value
                    | Word::Set
                    | Word::Allow
            )
    });
    if !known {
        return Says::Nothing;
    }
    let toward = words.contains(&Word::Until) || words.contains(&Word::To);
    let said = match later {
        Later::Hours(n) => hours_added(words).map(|said| said == *n),
        Later::Until { .. } if toward && words.contains(&Word::Value) => Some(true),
        Later::Until { .. } => place.until.as_ref().and_then(|u| names_moment(words, u)),
    };
    match said {
        Some(true) => Says::This,
        Some(false) => Says::Another,
        // An amount the change is not made in is about its length all the same.
        None if hours_added(words).is_some() || toward => Says::Another,
        None => Says::Nothing,
    }
}

/// Whether `message` itself asks for `change`, plainly and for the same shift or project.
#[must_use]
pub fn states(message: &str, change: &Change, place: &Place) -> bool {
    let words = read(message, &named(change, place));
    let has = |w: &Word| words.contains(w);
    let another = place.others.iter().any(|name| names(message, name));
    if has(&Word::No) || has(&Word::Not) || another {
        return false;
    }
    let names_shift = has(&Word::Shift);
    let scope_fits = if change.for_project() {
        has(&Word::Project) && !names_shift
    } else {
        !has(&Word::Project) && (place.expected || names(message, &place.shift))
    };
    if !scope_fits {
        return false;
    }
    let (mut stated, mut carried) = (false, None);
    for (clause, question) in clauses(&words) {
        let polite = matches!(clause.iter().find(|w| **w != Word::Filler), Some(Word::Ask));
        if question && !polite {
            carried = None;
            continue;
        }
        let says = match change {
            Change::Extend { later, .. } => length_clause(&clause, later, place),
            Change::Rule { rule, value, .. } => {
                rule_clause(&clause, rule, value.as_deref(), carried)
            }
        };
        match says {
            Says::This => stated = true,
            Says::Another => return false,
            Says::Nothing => {}
        }
        carried = switch(&clause, carried).filter(|_| !clause.contains(&Word::Unread));
    }
    stated
}

/// Whether `message` holds the shift's name `name`, as words of its own.
fn names(message: &str, name: &str) -> bool {
    let (text, name) = (plain(message), plain(name));
    !name.is_empty()
        && (0..text.len()).any(|at| {
            (at == 0 || ends_word(&text, at))
                && text[at..].starts_with(&name)
                && ends_word(&text, at + name.len())
        })
}

/// Whether `message` answers a question with an ordinary yes, alone or first of all.
#[must_use]
pub fn agrees(message: &str) -> bool {
    let words = read(message, &[]);
    let said = words
        .iter()
        .position(|w| !matches!(w, Word::Yes | Word::Fine | Word::Filler | Word::Quote))
        .unwrap_or(words.len());
    let (opening, after) = words.split_at(said);
    let strong = opening.contains(&Word::Yes);
    let ends = !matches!(after.first(), Some(Word::Unread | Word::Question));
    (strong || (opening.contains(&Word::Fine) && ends))
        && after.first() != Some(&Word::Question)
        && !words.contains(&Word::No)
}

/// Whether `message` may ask for a change of a shift's rules or deadline at all.
#[must_use]
pub fn may_ask(message: &str) -> bool {
    read(message, &[]).iter().any(|w| {
        matches!(
            w,
            Word::Allow
                | Word::Deny
                | Word::Set
                | Word::Unset
                | Word::Category(_)
                | Word::More
                | Word::Until
                | Word::Hour
                | Word::Hours
                | Word::TwoHours
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(until: Option<Moment>) -> Place {
        Place {
            shift: "night".to_owned(),
            expected: true,
            others: vec!["other".to_owned()],
            until,
        }
    }

    fn rule(rule: &str, value: &str, project: bool) -> Change {
        Change::Rule {
            rule: rule.to_owned(),
            value: Some(value.to_owned()),
            shift: (!project).then(|| "night".to_owned()),
        }
    }

    fn category(of: &str, value: &str) -> Change {
        rule(&format!("elevation.{of}.policy"), value, false)
    }

    fn hours(n: i64) -> Change {
        Change::Extend {
            later: Later::Hours(n),
            shift: "night".to_owned(),
        }
    }

    fn says(message: &str, change: &Change) -> bool {
        states(message, change, &place(None))
    }

    #[test]
    fn every_line_of_the_table_has_a_meaning_and_no_phrase_is_empty() {
        for line in TABLE
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let (name, phrases) = line.split_once('\t').expect("a tab parts the line");
            assert!(meaning(name).is_some(), "{name}");
            assert!(phrases.split('|').all(|p| !plain(p).is_empty()), "{line}");
        }
    }

    #[test]
    fn a_plain_request_for_a_category_is_taken_at_its_word() {
        for (message, of) in [
            ("allow daemons for this shift", "daemons"),
            ("Allow daemons.", "daemons"),
            ("you can run background services now", "daemons"),
            ("let it install a global package", "global-packages"),
            ("can you allow docker containers for tonight?", "containers"),
            ("please allow daemons and sudo", "sudo"),
            ("fix the failing test, and allow `sudo` for now", "sudo"),
            ("and allow daemons tonight", "daemons"),
            ("set elevation.sudo.policy to allow", "sudo"),
            ("اسمح بخدمات الخلفية لهذه الوردية", "daemons"),
            ("اسمح بـ sudo الآن", "sudo"),
            ("इस शिफ्ट के लिए डेमन की अनुमति दें", "daemons"),
            ("このシフトだけデーモンを許可してください", "daemons"),
            ("разреши фоновые службы на эту смену", "daemons"),
            ("请允许后台服务", "daemons"),
        ] {
            assert!(says(message, &category(of, "allow")), "{message}");
            assert!(!says(message, &category(of, "deny")), "{message}");
        }
        for message in [
            "don't allow sudo",
            "block sudo again",
            "禁止sudo",
            "запрети sudo",
        ] {
            assert!(!says(message, &category("sudo", "allow")), "{message}");
        }
        assert!(says("block sudo again", &category("sudo", "deny")));
        assert!(says("never allow sudo", &category("sudo", "deny")));
    }

    #[test]
    fn a_message_about_something_else_states_no_change() {
        for (message, change) in [
            ("run the tests one more time", hours(200)),
            ("run the tests one more time", hours(1)),
            ("keep going until everything is done", hours(1000)),
            ("what is left on item 3?", hours(3)),
            ("item 3 took 2 hours", hours(2)),
            ("extend it by 2 hours if item 3 is not done", hours(2)),
            ("should we extend it by 2 hours?", hours(2)),
            ("extend it by 2 hours", hours(20)),
            ("extend it by 1.5 hours", hours(5)),
            (
                "fix the failing test in packages/core",
                rule("elevation.global-packages.policy", "allow", true),
            ),
            (
                "what does elevation mean?",
                rule("elevation.sudo.policy", "allow", true),
            ),
            ("never allow daemons", category("daemons", "allow")),
            (
                "allow daemons, no, wait, leave it",
                category("daemons", "allow"),
            ),
            (
                "allow daemons for this shift only",
                rule("elevation.daemons.policy", "allow", true),
            ),
            (
                "allow daemons",
                rule("elevation.daemons.policy", "allow", true),
            ),
            (
                "allow daemons for the other shift",
                category("daemons", "allow"),
            ),
            ("allow sudo and deny daemons", category("daemons", "allow")),
            (
                "the docs say \"allow daemons\"",
                category("daemons", "allow"),
            ),
            (
                "look at this readme:\nallow daemons",
                category("daemons", "allow"),
            ),
            ("> allow daemons", category("daemons", "allow")),
            ("the agent asked to allow sudo", category("sudo", "allow")),
            ("set stallMax to 14", rule("stallMax", "4", false)),
            ("yes", category("sudo", "allow")),
        ] {
            assert!(!says(message, &change), "{message}: {change:?}");
        }
        // A shift that is neither the conversation's own nor the only one is named, or asked about.
        let elsewhere = Place {
            expected: false,
            ..place(None)
        };
        let daemons = category("daemons", "allow");
        assert!(!states("allow daemons", &daemons, &elsewhere));
        assert!(states("allow daemons for night", &daemons, &elsewhere));
        let other = Place {
            shift: "other".to_owned(),
            others: vec!["night".to_owned()],
            ..place(None)
        };
        assert!(!states(
            "extend the night shift by 2 hours",
            &hours(2),
            &other
        ));
    }

    #[test]
    fn a_length_is_read_as_people_write_it() {
        for (message, n) in [
            ("extend it by 12 hours please", 12),
            ("3 more hours", 3),
            ("add 3h more please", 3),
            ("give it two more hours", 2),
            ("another hour", 1),
            ("can you extend the shift by three hours?", 3),
            ("keep it running for 2 more hours, thanks", 2),
            ("مدد الوردية ساعتين", 2),
            ("مدد ٣ ساعات", 3),
            ("शिफ्ट को 2 घंटे बढ़ा दो", 2),
            ("シフトを2時間延長してください", 2),
            ("продли смену на 3 часа", 3),
            ("延长两个小时", 2),
        ] {
            assert!(says(message, &hours(n)), "{message}");
            assert!(!says(message, &hours(n + 1)), "{message}");
        }
    }

    #[test]
    fn a_time_of_day_is_the_next_one() {
        let until = |hour, minute, days| {
            let moment = Moment {
                days,
                hour,
                minute,
                soon: days == 0,
            };
            let change = Change::Extend {
                later: Later::Until {
                    at: 0,
                    typed: "2026-12-20T18:00".to_owned(),
                },
                shift: "night".to_owned(),
            };
            move |message: &str| states(message, &change, &place(Some(moment)))
        };
        assert!(until(12, 0, 0)("keep it running till noon"));
        assert!(until(12, 0, 0)("until noon"));
        assert!(!until(13, 0, 0)("until noon"));
        assert!(until(6, 0, 0)("till 6") && until(18, 0, 0)("till 6"));
        assert!(until(18, 0, 0)("extend to 6pm") && !until(6, 0, 0)("extend to 6pm"));
        assert!(until(18, 30, 0)("extend the deadline to 18:30"));
        assert!(!until(18, 0, 1)("till 6"), "the day after");
        assert!(until(9, 0, 1)("until 9 am tomorrow"));
        assert!(until(0, 0, 0)("until midnight"));
        assert!(until(18, 0, 0)("extend until 2026-12-20T18:00"));
        assert!(!until(18, 0, 0)("run until the time I give you"));
        assert!(until(12, 0, 0)("حتى الظهر") && until(12, 0, 0)("正午まで延長して"));
        assert!(until(18, 0, 0)("продли до 18 часов") && until(18, 0, 0)("延长到下午6点"));
        assert!(until(12, 0, 0)("दोपहर तक चलने दो"));
    }

    #[test]
    fn any_rule_is_set_by_its_name_and_value() {
        assert!(says("set stallMax to 4", &rule("stallMax", "4", false)));
        assert!(says(
            "stall max = 4".replace(" =", "").as_str(),
            &rule("stallMax", "4", false)
        ));
        assert!(says(
            "set the verification profile to strict",
            &rule("shift.verificationProfile", "strict", false)
        ));
        assert!(says(
            "forbiddenCommands: git push|git tag$ for this project",
            &rule("forbiddenCommands", "git push|git tag$", true)
        ));
        assert!(says(
            "turn off receiptsAutoCommit",
            &rule("receiptsAutoCommit", "false", false)
        ));
        assert!(!says(
            "turn on receiptsAutoCommit",
            &rule("receiptsAutoCommit", "false", false)
        ));
    }

    #[test]
    fn an_ordinary_yes_is_one_in_six_languages() {
        for yes in [
            "yes",
            "Yes!",
            "yes please, and fix the test in item 3",
            "ok",
            "go ahead",
            "👍",
            "نعم",
            "أيوا، تمام",
            "हाँ",
            "ठीक है",
            "はい",
            "はい、お願いします",
            "да",
            "хорошо",
            "是的",
            "好的",
        ] {
            assert!(agrees(yes), "{yes}");
        }
        for other in [
            "no",
            "yes? what for?",
            "yes, but wait",
            "ok how is item 3 doing",
            "yesterday it failed",
            "cancel",
            "لا",
            "नहीं",
            "いいえ",
            "нет",
            "不",
            "好像不行",
            "",
            "please",
        ] {
            assert!(!agrees(other), "{other}");
        }
    }
}
