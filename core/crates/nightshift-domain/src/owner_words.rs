//! What an owner's whole message says about one change of an armed shift: whether it asks for
//! exactly that change, and whether it answers the question about it with a yes or a no.
//!
//! Closed by default. A message counts only when all of it is one of the forms of
//! `owner_words.tsv`, in one language, filled in with the change itself. One word more, a question
//! mark, a condition, a limit or a second sentence, and it says nothing here: the change is then put
//! to the owner as a question, which costs one answer, never a wrong change.

use std::sync::LazyLock;

use regex::Regex;

use crate::owner_request::{Change, Later, Proposal, BUILT_IN};

/// The forms, as data: `language<TAB>row<TAB>pattern`.
const TABLE: &str = include_str!("owner_words.tsv");

/// The language used when a message tells none.
const DEFAULT: &str = "en";

static ROWS: LazyLock<Vec<[&'static str; 3]>> = LazyLock::new(|| {
    TABLE
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut cells = l.splitn(3, '\t');
            Some([cells.next()?, cells.next()?, cells.next()?])
        })
        .collect()
});

static LANGUAGES: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    let mut all: Vec<&str> = ROWS.iter().map(|r| r[0]).collect();
    all.dedup();
    all
});

fn row(language: &str, name: &str) -> Option<&'static str> {
    ROWS.iter()
        .find(|r| r[0] == language && r[1] == name)
        .map(|r| r[2])
}

/// Whether `c` belongs to a script written without blanks between its words.
fn unspaced(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

fn digit(c: char, zero: char) -> char {
    char::from_digit(u32::from(c) - u32::from(zero), 10).unwrap_or(c)
}

/// `text` with the differences that change no word taken out: case, the marks and letter forms
/// writers leave out, the digits and commas of other scripts, invisible characters, repeated
/// blanks, and the blanks beside a comma or a script that has none.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars().flat_map(char::to_lowercase) {
        let c = match c {
            '\u{0640}'
            | '\u{064b}'..='\u{0652}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2060}'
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
            '،' | '、' | '，' => ',',
            '。' | '।' => '.',
            '！' => '!',
            // A line break parts sentences, so it stays and nothing matches it.
            '\n' | '\r' => '\n',
            c if c.is_whitespace() => ' ',
            c => c,
        };
        let joins = |c: char| c == ',' || unspaced(c);
        let last = out.chars().last();
        if c == ' ' && last.is_none_or(|l| l == ' ' || joins(l)) {
            continue;
        }
        if joins(c) && last == Some(' ') {
            out.pop();
        }
        out.push(c);
    }
    out
}

/// A moment seen from the time a message was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub hour: u32,
    pub minute: u32,
    /// The moment is within a day of the message, so its time of day names it.
    pub soon: bool,
}

/// What a message may leave out of a change, as its conversation knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    /// The change is for the only armed shift, or the one this conversation works, so a message
    /// need not name it.
    pub expected: bool,
    /// The moment a shift is extended to.
    pub until: Option<Moment>,
}

/// The category a rule allows or denies, when `rule` is one's policy.
fn category(rule: &str) -> Option<&str> {
    rule.strip_prefix("elevation.")?.strip_suffix(".policy")
}

/// What kind of change it is: which question asks about it, and which short answers are clear.
#[must_use]
pub fn act(change: &Change) -> &'static str {
    match change {
        Change::Extend { .. } => "extend",
        Change::Rule { rule, value, .. } if category(rule).is_some() => match value.as_deref() {
            Some("allow") => "allow",
            Some("deny") => "deny",
            _ => "set",
        },
        Change::Rule { .. } => "set",
        Change::Profile { .. } => "apply",
    }
}

/// A value a message can hold without a doubt of where it ends: one plain word.
fn one_word(value: &str) -> bool {
    let inner = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '+');
    value.chars().all(inner) && value.ends_with(|c: char| c.is_ascii_alphanumeric())
}

/// The parts of a pattern that a change fills in.
const PARTS: [&str; 10] = [
    "cat", "hours", "more", "n", "rule", "scope", "shift", "target", "time", "value",
];

/// The patterns of one language, filled in with one change, or open to any when there is none.
struct Forms<'a> {
    language: &'static str,
    change: Option<(&'a Change, &'a Place)>,
}

impl Forms<'_> {
    /// The row `name` as a regular expression; `None` when it needs something the change has not.
    fn row(&self, name: &str) -> Option<String> {
        row(self.language, name).and_then(|r| self.pattern(&plain(r)))
    }

    fn pattern(&self, row: &str) -> Option<String> {
        let mut out = String::from("(?:");
        let mut rest = row;
        while let Some(c) = rest.chars().next() {
            rest = &rest[c.len_utf8()..];
            match c {
                '(' | '[' => out.push_str("(?:"),
                ']' => out.push_str(")?"),
                ')' | '|' => out.push(c),
                '_' => out.push(' '),
                '~' => out.push_str(self.gap()),
                '{' => {
                    let (name, after) = rest.split_once('}')?;
                    out.push_str(&self.slot(name)?);
                    rest = after;
                }
                c => out.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
            }
        }
        out.push(')');
        Some(out)
    }

    /// What parts two short phrases: a comma or a blank, or nothing where words have no blanks.
    fn gap(&self) -> &'static str {
        if matches!(self.language, "ja" | "zh") {
            "[, ]?"
        } else {
            "[, ]"
        }
    }

    /// Any of `options` that is there.
    fn any(options: impl IntoIterator<Item = Option<String>>) -> Option<String> {
        let all: Vec<String> = options.into_iter().flatten().collect();
        (!all.is_empty()).then(|| format!("(?:{})", all.join("|")))
    }

    fn slot(&self, name: &str) -> Option<String> {
        if self.change.is_none() && PARTS.contains(&name) {
            return Some(".*".to_owned());
        }
        let literal = |text: &str| regex::escape(&plain(text));
        let hours = match self.change {
            Some((
                Change::Extend {
                    later: Later::Hours(n),
                    ..
                },
                _,
            )) => Some(*n),
            _ => None,
        };
        match (name, self.change) {
            ("n", _) => {
                let n = hours?;
                let words = row(self.language, "number")?;
                let nth = usize::try_from(n - 1).ok()?;
                let word = words
                    .split('|')
                    .nth(nth)
                    .into_iter()
                    .flat_map(|w| w.split('/'));
                Self::any(word.map(|w| Some(literal(w))).chain([Some(n.to_string())]))
            }
            ("hours" | "more", _) => {
                let n = hours?;
                Self::any([self.row(name), self.row(&format!("{name}.{n}"))])
            }
            (
                "time",
                Some((
                    Change::Extend {
                        later: Later::Until { typed, .. },
                        ..
                    },
                    place,
                )),
            ) => {
                let typed = one_word(typed).then(|| literal(typed));
                Self::any([typed, place.until.and_then(|u| self.time_of_day(u))])
            }
            ("cat", Some((Change::Rule { rule, .. }, _))) => {
                self.row(&format!("cat.{}", category(rule)?))
            }
            ("rule", Some((Change::Rule { rule, .. }, _))) => Some(literal(rule)),
            ("rule", Some((Change::Profile { profile, .. }, _))) => Some(literal(profile)),
            ("value", Some((Change::Rule { value, .. }, _))) => {
                value.as_deref().filter(|v| one_word(v)).map(literal)
            }
            ("value", Some((Change::Profile { profile, .. }, _))) => {
                one_word(profile).then(|| literal(profile))
            }
            ("shift", Some((change, _))) => change.shift().map(literal),
            ("scope" | "target", Some((change, place))) => {
                if change.shift().is_none() {
                    return self.row("scope.project");
                }
                let named = self.row(&format!("{name}.named"))?;
                if !place.expected {
                    return Some(named);
                }
                let this = self.row(&format!("{name}.this"))?;
                Some(format!("(?:{named}|{this})?"))
            }
            _ => self.row(name),
        }
    }

    /// The ways to write a time of day that mean one moment: 24 hours, noon, midnight, and am and
    /// pm where a language has them. `6` and `6:30` are two moments, so they are none.
    fn time_of_day(&self, at: Moment) -> Option<String> {
        let Moment { hour, minute, soon } = at;
        if !soon {
            return None;
        }
        let half = if hour < 12 { "am" } else { "pm" };
        let twelve = (hour + 11) % 12 + 1;
        let minutes = if minute == 0 { "(?::00)?" } else { "" };
        let written = if minute == 0 {
            String::new()
        } else {
            format!(":{minute:02}")
        };
        let named = match (hour, minute) {
            (0, 0) => self.row("midnight"),
            (12, 0) => self.row("noon"),
            _ => None,
        };
        // With no am or pm, 10:30 and 12:30 may be either half of the day; 06:30 and 18:30 are one.
        let clock = (!(10..=12).contains(&hour)).then(|| format!("{hour:02}:{minute:02}"));
        let halved = self
            .row(half)
            .map(|h| format!("{twelve}{written}{minutes}{h}"));
        Self::any([clock, halved, named])
    }

    /// A whole message that is `options`, with what may open and close it.
    fn whole(&self, options: &str) -> Option<Regex> {
        let part = |name: &str| self.row(name).map_or_else(String::new, |p| format!("{p}?"));
        let (open, close) = (part("open"), part("close"));
        Regex::new(&format!("^{open}{options}{close}(?:\\.|!+)?$")).ok()
    }
}

/// The whole messages that ask for `change`, in each language that has a way to.
fn requests(change: &Change, place: &Place) -> Vec<Regex> {
    // The rows that fit, and the one that names no shift.
    let (names, here): (&[&str], Option<&str>) = match (change, act(change)) {
        (
            Change::Extend {
                later: Later::Hours(_),
                ..
            },
            _,
        ) => (&["extend"], Some("extend.here")),
        (Change::Extend { .. }, _) => (&["until"], Some("until.here")),
        (Change::Profile { .. }, _) => (&["apply"], None),
        (_, "allow") => (&["allow", "set"], None),
        (_, "deny") => (&["deny", "set"], None),
        _ => (&["set"], None),
    };
    let here = here.filter(|_| place.expected);
    let of = |language: &&'static str| {
        let forms = Forms {
            language,
            change: Some((change, place)),
        };
        let fitting = names.iter().chain(&here).map(|n| forms.row(n));
        let (asked, yes) = (Forms::any(fitting)?, forms.row("yes")?);
        forms.whole(&format!("(?:{yes}{})?{asked}", forms.gap()))
    };
    LANGUAGES.iter().filter_map(of).collect()
}

/// Whether the whole of `message` asks for `change` and nothing else.
#[must_use]
pub fn asks_for(message: &str, change: &Change, place: &Place) -> bool {
    // The forms are read without case, and a value is kept as it is written.
    let exact = match change {
        Change::Rule { value, .. } => {
            act(change) != "set" || value.as_ref().is_some_and(|v| message.contains(v))
        }
        Change::Extend { .. } => true,
        Change::Profile { profile, .. } => message.contains(profile),
    };
    let message = plain(message);
    exact && requests(change, place).iter().any(|f| f.is_match(&message))
}

/// The whole messages that say no, and those that say yes, to the change that does `act`, in each
/// language.
fn replies(act: &str) -> Vec<(Regex, Regex)> {
    let of = |language: &&'static str| {
        let forms = Forms {
            language,
            change: None,
        };
        // "Allow it" is clear about a change that allows or extends, and about no other.
        let clear = |name: &str| {
            forms
                .row(name)
                .filter(|_| matches!(act, "allow" | "extend"))
        };
        let extended = forms.row("yes.extend").filter(|_| act == "extend");
        let yes = Forms::any([forms.row("yes"), clear("yes.allow"), extended])?;
        let no = Forms::any([forms.row("no"), clear("no.allow")])?;
        let (either, gap) = (format!("(?:{yes}|{no})"), forms.gap());
        let refused = format!("(?:{either}{gap}){{0,2}}{no}(?:{gap}{either}){{0,2}}");
        let agreed = format!("{yes}(?:{gap}{yes}){{0,2}}");
        Some((forms.whole(&refused)?, forms.whole(&agreed)?))
    };
    LANGUAGES.iter().filter_map(of).collect()
}

/// What `message` is among `replies`: a no wherever one is among its parts.
fn reply(message: &str, replies: &[(Regex, Regex)]) -> Option<bool> {
    let message = plain(message);
    if replies.iter().any(|(no, _)| no.is_match(&message)) {
        return Some(false);
    }
    replies
        .iter()
        .any(|(_, yes)| yes.is_match(&message))
        .then_some(true)
}

/// Whether the whole of `message` is a yes or a no to the change that does `act`; `None` for
/// anything else, which answers nothing.
#[must_use]
pub fn answers(message: &str, act: &str) -> Option<bool> {
    reply(message, &replies(act))
}

/// Whether `message` has the shape of a request or of a yes, whatever it is about.
#[must_use]
pub fn may_matter(message: &str) -> bool {
    let message = plain(message);
    let shapes = ["allow", "deny", "set", "apply", "extend", "until", "yes"];
    LANGUAGES.iter().any(|language| {
        let forms = Forms {
            language,
            change: None,
        };
        shapes
            .iter()
            .filter_map(|shape| forms.whole(&forms.row(shape)?))
            .any(|form| form.is_match(&message))
    })
}

/// The language of `message` among those of the table, by the script it is written in.
#[must_use]
pub fn language_of(message: &str) -> &'static str {
    let has = |of: fn(char) -> bool| message.chars().any(of);
    if has(|c| matches!(c, '\u{3040}'..='\u{30ff}')) {
        "ja"
    } else if has(unspaced) {
        "zh"
    } else if has(|c| matches!(c, '\u{0900}'..='\u{097f}')) {
        "hi"
    } else if has(|c| matches!(c, '\u{0600}'..='\u{06ff}')) {
        "ar"
    } else if has(|c| matches!(c, '\u{0400}'..='\u{04ff}')) {
        "ru"
    } else {
        DEFAULT
    }
}

/// The plain question that names what `proposal` changes, where, and what it means for the agents.
#[must_use]
pub fn question(proposal: &Proposal, language: &str) -> String {
    let change = &proposal.change;
    let text = |name: &str| row(language, name).unwrap_or_default();
    let (shift, rule) = (change.shift().unwrap_or_default(), change.rule());
    let of_category = category(rule).map(|c| text(&format!("cat.{c}")));
    let named = of_category.and_then(|words| words.split('|').next());
    let reach = if change.shift().is_some() {
        "where.shift"
    } else {
        "where.project"
    };
    let value = |shown: &str| -> String {
        if shown == BUILT_IN {
            text("ask.built-in").to_owned()
        } else {
            shown.to_owned()
        }
    };
    text(&format!("ask.{}", act(change)))
        .replace("{where}", text(reach))
        .replace("{cat}", named.unwrap_or(rule))
        .replace("{shift}", shift)
        .replace("{rule}", rule)
        .replace("{old}", &value(&proposal.from))
        .replace("{new}", &value(&proposal.to))
}

/// [`question`], with the short answers that settle it.
#[must_use]
pub fn question_to_answer(proposal: &Proposal, language: &str) -> String {
    let answer = row(language, "answer").unwrap_or_default();
    format!("{} {answer}", question(proposal, language))
}

/// Whether `written`, all an agent wrote since the owner's last message, ends with `question` and
/// asks nothing else, so that a short answer can only be to it.
#[must_use]
pub fn puts(written: &str, question: &str) -> bool {
    let bare = |text: &str| {
        let kept: String = text
            .chars()
            .filter(|c| !matches!(c, '*' | '`' | '>'))
            .collect();
        crate::line_ends::one_line(&kept)
    };
    let (written, question) = (bare(written), bare(question));
    !question.is_empty()
        && written.ends_with(&question)
        && !written.replace(&question, "").split_whitespace().any(asks)
}

/// Whether the word asks something: a question mark inside a link's address asks nothing.
fn asks(word: &str) -> bool {
    let mut rest = word;
    while let Some(at) = rest.find(['?', '？', '؟']) {
        let before = &word[..word.len() - rest.len() + at];
        let mark = rest[at..].chars().next().map_or(1, char::len_utf8);
        rest = &rest[at + mark..];
        let in_address = before.contains('/') && rest.starts_with(|c: char| c.is_alphanumeric());
        if !in_address {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A change as the tables below name it: `allow sudo`, `allow sudo project`, `2 hours`,
    /// `until 18:00`, `stallMax 4`. The shift is `night`.
    fn change(name: &str) -> (Change, Option<Moment>) {
        let words: Vec<&str> = name.split(' ').collect();
        let shift = "night".to_owned();
        let rule = |rule: String, value: &str| Change::Rule {
            rule,
            value: Some(value.to_owned()),
            shift: (words.last() != Some(&"project")).then(|| "night".to_owned()),
        };
        match words[..] {
            [n, "hours"] => {
                let later = Later::Hours(n.parse().expect("a number"));
                (Change::Extend { later, shift }, None)
            }
            ["until", time] => {
                let (hour, minute) = time.split_once(':').expect("a time");
                let number = |n: &str| n.parse().expect("a number");
                let moment = Moment {
                    hour: number(hour),
                    minute: number(minute),
                    soon: true,
                };
                let typed = format!("2026-12-20T{time}");
                let later = Later::Until { at: 0, typed };
                (Change::Extend { later, shift }, Some(moment))
            }
            [to @ ("allow" | "deny"), of, ..] => (rule(format!("elevation.{of}.policy"), to), None),
            ["apply", profile] => (
                Change::Profile {
                    profile: profile.to_owned(),
                    shift,
                },
                None,
            ),
            [name, value, ..] => (rule(name.to_owned(), value), None),
            _ => panic!("{name}"),
        }
    }

    /// The whole messages that ask for the change `name`.
    fn forms_of(name: &str, expected: bool) -> Vec<Regex> {
        let (change, until) = change(name);
        requests(&change, &Place { expected, until })
    }

    fn fits(message: &str, forms: &[Regex]) -> bool {
        let message = plain(message);
        forms.iter().any(|f| f.is_match(&message))
    }

    /// Every change the tables name, and more near them.
    const CHANGES: [&str; 25] = [
        "allow sudo",
        "allow sudo project",
        "deny sudo",
        "deny sudo project",
        "allow daemons",
        "allow daemons project",
        "deny daemons",
        "allow containers",
        "allow containers project",
        "allow global-packages",
        "allow external-services",
        "1 hours",
        "2 hours",
        "3 hours",
        "5 hours",
        "12 hours",
        "20 hours",
        "until 18:00",
        "until 06:00",
        "until 12:00",
        "until 00:00",
        "until 10:30",
        "stallMax 4",
        "stallMax 4 project",
        "apply kept",
    ];

    /// Whole messages that ask for one change, which each names.
    const REQUESTS: &[(&str, &str)] = &[
        ("allow sudo", "allow sudo"),
        ("Allow daemons for this shift.", "allow daemons"),
        ("please allow background services, thanks", "allow daemons"),
        ("ok, allow docker for this shift only", "allow containers"),
        ("allow sudo for the shift night", "allow sudo"),
        ("enable global packages", "allow global-packages"),
        ("allow sudo for the whole project", "allow sudo project"),
        ("block sudo", "deny sudo"),
        ("set elevation.sudo.policy to allow", "allow sudo"),
        ("set stallMax to 4", "stallMax 4"),
        ("apply the profile kept", "apply kept"),
        ("set stallMax to 4 for this project", "stallMax 4 project"),
        ("extend by two hours", "2 hours"),
        ("two more hours", "2 hours"),
        ("extend it by 12 hours please", "12 hours"),
        ("add 3h more please", "3 hours"),
        ("another hour", "1 hours"),
        ("extend the night shift by 2 hours", "2 hours"),
        ("extend until 18:00", "until 18:00"),
        ("extend the shift to 6pm", "until 18:00"),
        ("extend it till 6 am", "until 06:00"),
        ("extend until noon", "until 12:00"),
        ("extend until 10:30 am", "until 10:30"),
        ("extend until 2026-12-20T18:00", "until 18:00"),
        ("اسمح بخدمات الخلفية لهذه الوردية", "allow daemons"),
        ("اسمح بـ sudo الآن", "allow sudo"),
        ("اسمح بـ sudo للمشروع كله", "allow sudo project"),
        ("امنع sudo", "deny sudo"),
        ("مدد الوردية ساعتين", "2 hours"),
        ("مدّد ٣ ساعات", "3 hours"),
        ("ساعتين إضافيتين، من فضلك", "2 hours"),
        ("مدد الوردية حتى منتصف الليل", "until 00:00"),
        ("允许sudo", "allow sudo"),
        ("请允许后台服务", "allow daemons"),
        ("本班次允许使用 docker。", "allow containers"),
        ("在整个项目允许sudo", "allow sudo project"),
        ("禁止sudo", "deny sudo"),
        ("延长两个小时", "2 hours"),
        ("把班次延长 3 小时吧", "3 hours"),
        ("延长到18:00", "until 18:00"),
        ("このシフトだけデーモンを許可してください", "allow daemons"),
        ("sudoを許可して", "allow sudo"),
        ("sudoを禁止して", "deny sudo"),
        ("シフトを2時間延長してください", "2 hours"),
        ("あと２時間延長して、お願いします", "2 hours"),
        ("正午まで延長して", "until 12:00"),
        ("इस शिफ्ट के लिए डेमन की अनुमति दें", "allow daemons"),
        ("sudo की अनुमति दो", "allow sudo"),
        ("sudo बंद करो", "deny sudo"),
        ("शिफ्ट को 2 घंटे बढ़ा दो", "2 hours"),
        ("कृपया शिफ्ट को १२ घंटे बढ़ाएँ", "12 hours"),
        ("разреши фоновые службы на эту смену", "allow daemons"),
        ("Разреши sudo, пожалуйста", "allow sudo"),
        ("запрети sudo", "deny sudo"),
        ("продли смену на 3 часа", "3 hours"),
        ("ещё два часа", "2 hours"),
        ("продли до полуночи", "until 00:00"),
    ];

    /// Messages that ask for nothing a command may do at once and are a yes to nothing: refusals,
    /// questions, conditions, limits, reports, quotations, pasted text, and words about other work.
    const ASKED_ABOUT: &[&str] = &[
        // Refusals.
        "absolutely not",
        "of course not",
        "definitely not",
        "ok, don't allow it",
        "yes, keep it denied",
        "yes, wait, cancel that",
        "never allow sudo",
        "don't allow sudo",
        "do not extend by 2 hours",
        "no, allow nothing",
        "I'd rather you did not",
        "حسنا، لا تسمح",
        "لا تسمح بـ sudo",
        "sudo غير مسموح",
        "sudo غير مسموح للمشروع كله",
        "好的，不允许",
        "不允许sudo",
        "不，允许sudo",
        "别延长两个小时",
        "好像不行",
        "はい、許可しないでください",
        "sudoは許可しないで",
        "いいです",
        "ठीक है, अनुमति न दें",
        "sudo की अनुमति मत दो",
        "давай не будем",
        "ладно, не разрешай",
        "не разрешай sudo",
        // Questions.
        "allow sudo?",
        "yes?",
        "yes? what for?",
        "is sudo allowed",
        "are daemons allowed",
        "would you allow sudo?",
        "should we extend it by 2 hours?",
        "can you allow docker containers for tonight?",
        "what does elevation mean?",
        "why do you need sudo",
        "أي خدمات؟",
        "أي",
        "هل تسمح بـ sudo",
        "允许sudo吗",
        "可以用sudo吗",
        "延长两个小时吗",
        "是吗",
        "好吗",
        "对吗",
        "可以吗",
        "行不行",
        "sudoを許可しますか",
        "いいですか",
        "क्या sudo की अनुमति दो",
        "разрешить sudo?",
        "да?",
        // Conditions, limits, times and reasons.
        "allow sudo, only for item 3",
        "allow sudo, just for this one command",
        "allow sudo, for 10 minutes",
        "allow sudo for tonight",
        "allow sudo until noon",
        "after the backup finishes, allow sudo",
        "as soon as item 3 is done, allow sudo",
        "after item 3, extend by 2 hours",
        "extend it by 2 hours if item 3 is not done",
        "extend by 2 hours because the build is slow",
        "extend by 2 hours at most",
        "yes, but only for item 3",
        "yes but wait",
        "yes if the tests pass",
        "اسمح بـ sudo إذا نجحت الاختبارات",
        "نعم لكن انتظر",
        "如果测试通过，允许sudo",
        "テストが通ったらsudoを許可して",
        "अगर टेस्ट पास हो तो sudo की अनुमति दो",
        "разреши sudo, если тесты пройдут",
        "да, но позже",
        // Reports, quotations, lists and pasted text.
        "item 3 took 2 hours",
        "2 hours later, the build failed again",
        "2 hours",
        "two hours left",
        "the docs say \"allow daemons\"",
        "\"allow sudo\"",
        "`allow sudo`",
        "> allow sudo",
        "the agent asked to allow sudo",
        "you can use docker on that server",
        "look at this readme:\nallow daemons",
        "fix this readme\n1. Install the package\n2. Enable docker\n3. Run it",
        "2. Enable docker",
        "Enable docker\nRun it",
        "allow sudo\nallow daemons",
        "yes\n\nallow: sudo",
        "<pre>yes</pre>",
        "أضفت ساعتين من الاختبارات",
        "あと2時間",
        "已经延长两个小时了",
        "прошло ещё два часа",
        // Other work, or more than one thing.
        "ok, now run the tests",
        "ok how is item 3 doing",
        "yes please, and fix the test in item 3",
        "fix the failing test, and allow sudo for now",
        "allow sudo and daemons",
        "allow sudo and deny daemons",
        "allow sudo. Then push",
        "allow everything",
        "allow daemons for the other shift",
        "run the tests one more time",
        "keep going until everything is done",
        "what is left on item 3?",
        "fix the failing test in packages/core",
        "yesterday it failed",
        "extend until 6",
        "extend until 10:30",
        "extend until noon tomorrow",
        "extend it by 1.5 hours",
        "extend it by 1,2 hours",
        "set stallMax to 4 or 5",
        "set stallMax to 14",
        "good",
        "great work",
        "thanks",
        "please",
        "",
    ];

    const ACTS: [&str; 5] = ["allow", "deny", "extend", "set", "apply"];

    #[test]
    fn a_whole_message_that_asks_for_a_change_asks_for_that_one_alone() {
        for name in CHANGES {
            let forms = forms_of(name, true);
            assert_eq!(forms.len(), LANGUAGES.len(), "{name}");
            for (message, asked) in REQUESTS {
                assert!(CHANGES.contains(asked), "{asked}");
                assert_eq!(fits(message, &forms), name == *asked, "{message}: {name}");
            }
        }
        for act in ACTS {
            let replies = replies(act);
            for (message, _) in REQUESTS {
                assert_eq!(reply(message, &replies), None, "{message}: {act}");
            }
        }
    }

    #[test]
    fn a_message_with_anything_left_over_asks_for_nothing_and_agrees_to_nothing() {
        for name in CHANGES {
            let forms = forms_of(name, true);
            for message in ASKED_ABOUT {
                assert!(!fits(message, &forms), "{message}: {name}");
            }
        }
        for act in ACTS {
            let replies = replies(act);
            for message in ASKED_ABOUT {
                assert_ne!(reply(message, &replies), Some(true), "{message}: {act}");
            }
        }
    }

    #[test]
    fn a_shift_that_is_not_the_conversations_own_is_named_or_asked_about() {
        for name in CHANGES {
            let forms = forms_of(name, false);
            for (message, _) in REQUESTS.iter().filter(|(_, asked)| *asked == name) {
                let says_which = message.contains("night") || name.ends_with("project");
                assert_eq!(fits(message, &forms), says_which, "{message}");
            }
        }
    }

    #[test]
    fn a_value_that_could_hold_more_of_the_message_is_asked_about() {
        let set = |rule: &str, value: &str| Change::Rule {
            rule: rule.to_owned(),
            value: Some(value.to_owned()),
            shift: Some("night".to_owned()),
        };
        let place = Place {
            expected: true,
            until: None,
        };
        let commands = |value: &str| set("forbiddenCommands", value);
        let only = "git push only after the tests";
        for (message, change) in [
            (format!("set forbiddenCommands to {only}"), commands(only)),
            ("set forbiddenCommands to x?".to_owned(), commands("x?")),
            ("set forbiddenCommands to X".to_owned(), commands("x")),
        ] {
            assert!(!asks_for(&message, &change, &place), "{message}");
        }
        let nothing = Change::Rule {
            rule: "stallMax".to_owned(),
            value: None,
            shift: Some("night".to_owned()),
        };
        assert!(!asks_for("set stallMax to", &nothing, &place));
    }

    #[test]
    fn a_whole_yes_and_a_whole_no_are_told_in_six_languages() {
        for yes in [
            "yes",
            "Yes!",
            "yes please",
            "ok",
            "OK.",
            "Sure, go ahead",
            "go ahead",
            "👍",
            "allow it",
            "allow it please",
            "Yes, allow it.",
            "نعم",
            "أيوا، تمام",
            "تمام",
            "اسمح بذلك",
            "हाँ",
            "ठीक है",
            "जी हाँ, अनुमति दें",
            "はい",
            "はい、お願いします",
            "許可して",
            "да",
            "Хорошо",
            "да, разреши",
            "是的",
            "好的，允许",
            "可以",
        ] {
            assert_eq!(answers(yes, "allow"), Some(true), "{yes}");
        }
        for no in [
            "no",
            "No, thanks",
            "cancel",
            "no, leave it",
            "don't allow it",
            "Absolutely not!",
            "yes, keep it denied",
            "ok, don't allow it",
            "لا",
            "لا، شكرا",
            "حسنا، لا تسمح",
            "नहीं",
            "ठीक है, अनुमति न दें",
            "いいえ",
            "はい、許可しないでください",
            "нет",
            "давай не будем",
            "ладно, не разрешай",
            "不",
            "不行",
            "好的，不允许",
        ] {
            assert_eq!(answers(no, "allow"), Some(false), "{no}");
        }
        for extended in [
            "extend it",
            "yes, extend it",
            "продли",
            "延长",
            "延長して",
            "बढ़ा दो",
            "مددها",
        ] {
            assert_eq!(answers(extended, "extend"), Some(true), "{extended}");
            assert_eq!(answers(extended, "allow"), None, "{extended}");
        }
        // To a change that forbids, "allow it" and "deny it" may mean either thing.
        for unclear in ["allow it", "yes, allow it", "deny it", "允许", "запрети"] {
            for act in ["deny", "set"] {
                assert_eq!(answers(unclear, act), None, "{unclear}: {act}");
            }
        }
    }

    /// Each row that reads what the owner says is a pattern once the change fills it.
    fn every_form_compiles(language: &'static str, change: &Change, place: &Place) {
        for row in ROWS.iter().filter(|r| r[0] == language) {
            if ["ask", "where", "answer"]
                .iter()
                .any(|t| row[1].starts_with(t))
            {
                continue;
            }
            let forms = Forms {
                language,
                change: Some((change, place)),
            };
            if let Some(form) = forms.row(row[1]) {
                assert!(Regex::new(&form).is_ok(), "{row:?}: {form}");
            }
        }
    }

    #[test]
    fn every_language_has_every_form_and_a_question_that_names_the_change() {
        for language in LANGUAGES.iter() {
            assert_eq!(
                language_of(row(language, "ask.allow").expect("a row")),
                *language
            );
            for name in CHANGES {
                let (change, until) = change(name);
                let proposal = Proposal {
                    change: change.clone(),
                    from: "\"then\"".to_owned(),
                    to: "\"now\"".to_owned(),
                    settled: false,
                };
                let asked = question_to_answer(&proposal, language);
                let mut parts = vec![change.rule(), change.shift().unwrap_or("")];
                if !matches!(change, Change::Profile { .. }) {
                    parts.extend(["\"then\"", "\"now\""]);
                }
                for part in parts {
                    assert!(asked.contains(part), "{language} {name}: {asked}");
                }
                assert!(!asked.contains(['{', '}']), "{asked}");
                let place = Place {
                    expected: true,
                    until,
                };
                every_form_compiles(language, &change, &place);
            }
        }
    }

    #[test]
    fn a_question_is_put_when_it_is_the_last_and_the_only_one() {
        let question = "Allow sudo until the shift night ends? Answer \"yes\" or \"no\".";
        for put in [
            format!("Recorded: [Prices](/projects/p1?tab=decisions&at=x). {question}"),
            question.to_owned(),
            format!("Item 3 is done.\n\n**{question}**\n"),
            format!("{question}\n{question}"),
        ] {
            assert!(puts(&put, question), "{put}");
        }
        for other in [
            format!("Is it in [the list](/projects/p1?tab=x)? {question}"),
            String::new(),
            "Allow sudo? Answer \"yes\" or \"no\".".to_owned(),
            format!("{question} Shall I run the tests too?"),
            format!("Shall I run the tests? {question}"),
            format!("{question}\nSay yes and I push."),
            "你要继续吗？".to_owned() + question,
        ] {
            assert!(!puts(&other, question), "{other}");
        }
    }
}
