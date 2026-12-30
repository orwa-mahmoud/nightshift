//! A sentence written for a person, with the key and values a page words it from in its own
//! language. The English is what a terminal prints; a page that has wording for the key says it in
//! the reader's language, and one that has none shows the English.

/// `said!("key", "English with {name}", name = value)`. The English names each value it holds, so
/// a value the sentence leaves out does not compile. A value is text that stays as it is, such as
/// a path or a command, or a phrase of its own (a `Said`), or a list of them (a `Listed`).
macro_rules! said {
    ($key:literal, $text:literal $(, $name:ident = $value:expr)* $(,)?) => {{
        $(let $name = $crate::record::said::Phrase::phrase(&$value);)*
        $crate::record::said::Said {
            text: format!($text $(, $name = $name.0)*),
            words: $crate::record::said::Words {
                key: $key.to_owned(),
                values: vec![$((stringify!($name), $name.1)),*],
            },
        }
    }};
}
pub(crate) use said;

/// The key a page words a sentence from, and the values it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    pub key: String,
    pub values: Vec<(&'static str, Value)>,
}

/// One value a sentence names: text that stays as it is, a moment a page writes on the reader's
/// clock, a phrase a page words in its own language, or a list of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    /// In seconds since 1970.
    Moment(i64),
    Words(Words),
    /// Phrases a page joins with its own "and", or with its own "or" when `or` is set.
    List {
        all: Vec<Value>,
        or: bool,
    },
}

impl Value {
    /// The value with `map` applied to each text it holds.
    #[must_use]
    pub fn map_text(self, map: &dyn Fn(&str) -> String) -> Self {
        match self {
            Self::Text(text) => Self::Text(map(&text)),
            Self::Moment(at) => Self::Moment(at),
            Self::Words(words) => Self::Words(words.map_text(map)),
            Self::List { all, or } => Self::List {
                all: all.into_iter().map(|v| v.map_text(map)).collect(),
                or,
            },
        }
    }

    /// The value as JSON: a string, `{ at }`, `{ key, values }`, or `{ all, or }`.
    #[must_use]
    pub fn json(&self) -> serde_json::Value {
        match self {
            Self::Text(text) => serde_json::Value::String(text.clone()),
            Self::Moment(at) => serde_json::json!({ "at": at }),
            Self::Words(words) => words.json(),
            Self::List { all, or } => serde_json::json!({
                "all": all.iter().map(Self::json).collect::<Vec<_>>(),
                "or": or,
            }),
        }
    }
}

impl Words {
    /// The words with `map` applied to each text value.
    #[must_use]
    pub fn map_text(self, map: &dyn Fn(&str) -> String) -> Self {
        Self {
            key: self.key,
            values: self
                .values
                .into_iter()
                .map(|(name, value)| (name, value.map_text(map)))
                .collect(),
        }
    }

    /// The words as JSON: `{ key, values }`.
    #[must_use]
    pub fn json(&self) -> serde_json::Value {
        let values: serde_json::Map<String, serde_json::Value> = self
            .values
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.json()))
            .collect();
        serde_json::json!({ "key": self.key, "values": values })
    }
}

/// A sentence, and the words a page puts it in. Made with `said!`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub text: String,
    pub words: Words,
}

impl Said {
    /// The same sentence with `map` applied to its English and to each text value.
    #[must_use]
    pub fn map_text(self, map: &dyn Fn(&str) -> String) -> Self {
        Self {
            text: map(&self.text),
            words: self.words.map_text(map),
        }
    }

    /// The same words beside another English sentence, such as one that names a command a page has
    /// no use for.
    #[must_use]
    pub fn with_text(self, text: String) -> Self {
        Self { text, ..self }
    }
}

/// The English of a sentence, for what tells it in no other language.
impl From<Said> for String {
    fn from(said: Said) -> Self {
        said.text
    }
}

/// Phrases a sentence names as one list, joined in English by `joint`, and the last two by
/// `last`. A page joins them with its own "and", or "or" when `or` is set.
pub struct Listed {
    pub all: Vec<Said>,
    pub joint: &'static str,
    pub last: &'static str,
    pub or: bool,
}

impl Listed {
    /// Phrases joined by `joint` throughout, read as "and".
    #[must_use]
    pub fn and(all: Vec<Said>, joint: &'static str) -> Self {
        Self {
            all,
            joint,
            last: joint,
            or: false,
        }
    }

    /// Phrases joined as English joins choices: "a or b", "a, b, or c".
    #[must_use]
    pub fn or(all: Vec<Said>) -> Self {
        let last = if all.len() == 2 { " or " } else { ", or " };
        Self {
            all,
            joint: ", ",
            last,
            or: true,
        }
    }
}

/// A moment, in seconds since 1970, which is how the English says it.
pub struct Moment(pub i64);

/// A value of a sentence: its English, and what a page words it from.
pub trait Phrase {
    fn phrase(self) -> (String, Value);
}

impl<T: std::fmt::Display + ?Sized> Phrase for &T {
    fn phrase(self) -> (String, Value) {
        let text = self.to_string();
        (text.clone(), Value::Text(text))
    }
}

impl Phrase for &Moment {
    fn phrase(self) -> (String, Value) {
        (self.0.to_string(), Value::Moment(self.0))
    }
}

impl Phrase for &Said {
    fn phrase(self) -> (String, Value) {
        (self.text.clone(), Value::Words(self.words.clone()))
    }
}

impl Phrase for &&Said {
    fn phrase(self) -> (String, Value) {
        (*self).phrase()
    }
}

impl Phrase for &Listed {
    fn phrase(self) -> (String, Value) {
        let mut text = String::new();
        for (at, one) in self.all.iter().enumerate() {
            if at + 1 == self.all.len() && at > 0 {
                text.push_str(self.last);
            } else if at > 0 {
                text.push_str(self.joint);
            }
            text.push_str(&one.text);
        }
        let all = self
            .all
            .iter()
            .map(|s| Value::Words(s.words.clone()))
            .collect();
        (text, Value::List { all, or: self.or })
    }
}
