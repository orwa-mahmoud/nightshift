//! `rules.json`, read strictly: the shipped template's objects, strings, booleans, integers and
//! string arrays, the workers block's fallback lists and custom workers, and nothing else. Comments,
//! trailing commas, fractions, `null` at the top level and unexpected nesting fail closed with a
//! named reason. A read yields rows, one per value, addressed by up to three path parts.

use crate::line_ends::without_mark;

/// What a row holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A JSON string, kept encoded.
    String,
    Bool,
    Number,
    /// The start of a string array; its entries follow as strings.
    Array,
    /// The start of an object block.
    Object,
    Null,
    /// A compact JSON value kept whole (a fallback list).
    Json,
}

impl Kind {
    #[must_use]
    pub fn code(self) -> char {
        match self {
            Self::String => 's',
            Self::Bool => 'b',
            Self::Number => 'n',
            Self::Array => 'a',
            Self::Object => 'o',
            Self::Null => 'z',
            Self::Json => 'j',
        }
    }
}

/// One value of the document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub p1: String,
    pub p2: String,
    pub p3: String,
    pub kind: Kind,
    /// The value as JSON text: an encoded string, `true`, a number, compact JSON; empty for a
    /// block or array start.
    pub value: String,
}

impl Row {
    fn new(p1: &str, p2: &str, p3: &str, kind: Kind, value: String) -> Self {
        Self {
            p1: p1.to_owned(),
            p2: p2.to_owned(),
            p3: p3.to_owned(),
            kind,
            value,
        }
    }

    /// The row as the shell reader printed it: tab-separated, the kind as one letter.
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}",
            self.p1,
            self.p2,
            self.p3,
            self.kind.code(),
            self.value
        )
    }
}

/// Settings blocks read one level deep.
/// The settings block that names who works a shift: each role's seat and fallback, the owner's
/// custom agents, and the tools each host's workers start with.
pub const AGENTS_BLOCK: &str = "agents";

const SETTINGS_BLOCKS: &[&str] = &[
    "shift",
    "handoff",
    "archive",
    "recovery",
    "receipts",
    "planRoom",
    "plan",
    "catalogs",
    "gates",
    "edgeCases",
    "shifts",
    "askOwner",
    "schedule",
    "loopGuard",
    "disk",
    "cleanup",
    "signing",
    "conversations",
];

type Read<T> = Result<T, &'static str>;

struct Scanner<'a> {
    src: &'a [u8],
    i: usize,
    rows: Vec<Row>,
}

/// Read `rules.json` text into rows, or the reason it fails closed.
///
/// # Errors
/// The named reason the document is not the accepted shape.
pub fn scan(text: &str) -> Result<Vec<Row>, &'static str> {
    read_object(text, |s, key| s.top_value(&key))
}

/// Read one object of string values (a tool-deny list, a session override).
///
/// # Errors
/// The named reason the document is not an object of strings.
pub fn scan_strings(text: &str) -> Result<Vec<Row>, &'static str> {
    read_object(text, |s, key| {
        if s.peek() != Some(b'"') {
            return Err("unknown type");
        }
        let text = s.string()?;
        s.rows
            .push(Row::new(&key, "", "", Kind::String, encode(&text)));
        Ok(())
    })
}

/// The rows `member` makes of each member of the one object `text` is.
fn read_object<'a>(
    text: &'a str,
    member: impl FnMut(&mut Scanner<'a>, String) -> Read<()>,
) -> Read<Vec<Row>> {
    let mut s = Scanner {
        src: without_mark(text).as_bytes(),
        i: 0,
        rows: Vec::new(),
    };
    s.skip_ws()?;
    if s.i >= s.src.len() {
        return Err("empty document");
    }
    if s.peek() != Some(b'{') {
        return Err("not a JSON object");
    }
    s.object(no_tab_or_newline, member)?;
    s.skip_ws()?;
    if s.i < s.src.len() {
        return Err("unexpected nesting");
    }
    Ok(s.rows)
}

fn no_tab_or_newline(key: &str) -> Read<()> {
    if key.contains(['\t', '\n']) {
        return Err("unexpected nesting");
    }
    Ok(())
}

fn no_tab_newline_or_dot(key: &str) -> Read<()> {
    if key.contains(['\t', '\n', '.']) {
        return Err("unexpected nesting");
    }
    Ok(())
}

impl Scanner<'_> {
    fn peek(&self) -> Option<u8> {
        self.src.get(self.i).copied()
    }

    fn skip_ws(&mut self) -> Read<()> {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
        match (self.peek(), self.src.get(self.i + 1)) {
            (Some(b'#'), _) | (Some(b'/'), Some(b'/' | b'*')) => Err("comment"),
            _ => Ok(()),
        }
    }

    /// An object: each key passes `check` before its colon, then `member` reads its value, the
    /// scanner standing on it.
    fn object(
        &mut self,
        mut check: impl FnMut(&str) -> Read<()>,
        mut member: impl FnMut(&mut Self, String) -> Read<()>,
    ) -> Read<()> {
        self.i += 1;
        self.skip_ws()?;
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(());
        }
        let mut first = true;
        loop {
            self.skip_ws()?;
            match self.peek() {
                Some(b'}') => {
                    if !first {
                        return Err("trailing comma");
                    }
                    self.i += 1;
                    return Ok(());
                }
                Some(b'"') => {}
                _ => return Err("not a JSON object"),
            }
            let key = self.string()?;
            check(&key)?;
            self.skip_ws()?;
            if self.peek() != Some(b':') {
                return Err("truncated JSON");
            }
            self.i += 1;
            self.skip_ws()?;
            member(self, key)?;
            first = false;
            if self.after_member(b'}')? {
                return Ok(());
            }
        }
    }

    /// After a member or entry: `true` when the closing `close` ended the container.
    fn after_member(&mut self, close: u8) -> Read<bool> {
        self.skip_ws()?;
        match self.peek() {
            Some(b',') => {
                self.i += 1;
                self.skip_ws()?;
                if self.peek() == Some(close) {
                    return Err("trailing comma");
                }
                Ok(false)
            }
            Some(c) if c == close => {
                self.i += 1;
                Ok(true)
            }
            _ => Err("truncated JSON"),
        }
    }

    fn string(&mut self) -> Read<String> {
        if self.peek() != Some(b'"') {
            return Err("invalid string");
        }
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        while let Some(c) = self.peek() {
            match c {
                b'"' => {
                    self.i += 1;
                    return Ok(String::from_utf8_lossy(&out).into_owned());
                }
                0..=0x1f => return Err("invalid string"),
                b'\\' => {
                    self.i += 1;
                    let e = self.peek().ok_or("invalid string")?;
                    match e {
                        b'"' | b'\\' | b'/' => out.push(e),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0c),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let hex = self
                                .src
                                .get(self.i + 1..self.i + 5)
                                .ok_or("invalid string")?;
                            let hex = std::str::from_utf8(hex).map_err(|_| "invalid string")?;
                            let code =
                                u32::from_str_radix(hex, 16).map_err(|_| "invalid string")?;
                            let ch = char::from_u32(code).unwrap_or('\u{fffd}');
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                            self.i += 4;
                        }
                        _ => return Err("invalid string"),
                    }
                    self.i += 1;
                }
                _ => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
        Err("invalid string")
    }

    fn digits(&mut self) -> Read<()> {
        if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
            return Err("unknown type");
        }
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        Ok(())
    }

    /// A whole number, no sign, fraction or exponent, no leading zero.
    fn number(&mut self) -> Read<String> {
        let start = self.i;
        match self.peek() {
            Some(b'0') => {
                self.i += 1;
                if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    return Err("unknown type");
                }
            }
            _ => self.digits()?,
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err("unknown type");
        }
        Ok(String::from_utf8_lossy(&self.src[start..self.i]).into_owned())
    }

    fn word(&mut self, word: &'static str) -> Read<&'static str> {
        if self.src.get(self.i..self.i + word.len()) != Some(word.as_bytes()) {
            return Err("unknown type");
        }
        self.i += word.len();
        Ok(word)
    }

    fn boolean(&mut self) -> Read<&'static str> {
        match self.peek() {
            Some(b't') => self.word("true"),
            _ => self.word("false"),
        }
    }

    /// A string array, its start row then one row per entry under `p1`/`p2`, entries at p2 or p3.
    fn string_array(&mut self, p1: &str, p2: &str, top: bool) -> Read<()> {
        self.i += 1;
        self.skip_ws()?;
        self.rows
            .push(Row::new(p1, p2, "", Kind::Array, String::new()));
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok(());
        }
        let mut idx = 0usize;
        let mut first = true;
        loop {
            self.skip_ws()?;
            match self.peek() {
                Some(b']') => {
                    if !first {
                        return Err("trailing comma");
                    }
                    self.i += 1;
                    return Ok(());
                }
                Some(b'"') => {}
                _ => return Err("unknown type"),
            }
            let text = encode(&self.string()?);
            let at = idx.to_string();
            self.rows.push(if top {
                Row::new(p1, &at, "", Kind::String, text)
            } else {
                Row::new(p1, p2, &at, Kind::String, text)
            });
            idx += 1;
            first = false;
            if self.after_member(b']')? {
                return Ok(());
            }
        }
    }

    fn top_value(&mut self, key: &str) -> Read<()> {
        match self.peek() {
            Some(b'"') => {
                let text = self.string()?;
                self.rows
                    .push(Row::new(key, "", "", Kind::String, encode(&text)));
            }
            Some(b't' | b'f') => {
                let word = self.boolean()?;
                self.rows
                    .push(Row::new(key, "", "", Kind::Bool, word.to_owned()));
            }
            Some(b'0'..=b'9') => {
                let n = self.number()?;
                self.rows.push(Row::new(key, "", "", Kind::Number, n));
            }
            Some(b'[') => self.string_array(key, "", true)?,
            Some(b'{') => {
                let handled = matches!(key, "toolDeny" | "elevation" | "retention" | AGENTS_BLOCK)
                    || SETTINGS_BLOCKS.contains(&key);
                if !handled {
                    return Err("unexpected nesting");
                }
                self.rows
                    .push(Row::new(key, "", "", Kind::Object, String::new()));
                match key {
                    "toolDeny" => self.named_strings(key)?,
                    "elevation" => self.elevation()?,
                    "retention" => self.retention()?,
                    AGENTS_BLOCK => self.agents()?,
                    _ => self.settings(key, "")?,
                }
            }
            _ => return Err("unknown type"),
        }
        Ok(())
    }

    fn named_strings(&mut self, p1: &str) -> Read<()> {
        let p1 = p1.to_owned();
        self.object(no_tab_or_newline, |s, key| {
            if s.peek() != Some(b'"') {
                return Err("unexpected nesting");
            }
            let text = s.string()?;
            s.rows
                .push(Row::new(&p1, &key, "", Kind::String, encode(&text)));
            Ok(())
        })
    }

    fn elevation(&mut self) -> Read<()> {
        self.object(no_tab_or_newline, |s, category| {
            if s.peek() != Some(b'{') {
                return Err("unexpected nesting");
            }
            s.rows.push(Row::new(
                "elevation",
                &category,
                "",
                Kind::Object,
                String::new(),
            ));
            s.object(no_tab_or_newline, |s, key| {
                if s.peek() != Some(b'"') {
                    return Err("unexpected nesting");
                }
                let text = s.string()?;
                s.rows.push(Row::new(
                    "elevation",
                    &category,
                    &key,
                    Kind::String,
                    encode(&text),
                ));
                Ok(())
            })
        })
    }

    /// The retention block: whole-number day settings, the `exclude` and `pin` path lists, and
    /// `policies`, kept whole as one compact JSON list.
    fn retention(&mut self) -> Read<()> {
        self.object(no_tab_or_newline, |s, key| {
            match (key.as_str(), s.peek()) {
                ("exclude" | "pin", Some(b'[')) => return s.string_array("retention", &key, false),
                ("policies", Some(b'[')) => {
                    let list = s.policies()?;
                    s.rows
                        .push(Row::new("retention", &key, "", Kind::Json, list));
                    return Ok(());
                }
                (_, Some(c)) if c.is_ascii_digit() => {}
                _ => return Err("unexpected nesting"),
            }
            let n = s.number()?;
            s.rows
                .push(Row::new("retention", &key, "", Kind::Number, n));
            Ok(())
        })
    }

    /// A list of retention policies: objects of strings and whole numbers, as compact JSON.
    fn policies(&mut self) -> Read<String> {
        self.i += 1;
        let mut entries: Vec<String> = Vec::new();
        loop {
            self.skip_ws()?;
            match self.peek() {
                Some(b']') if entries.is_empty() => {
                    self.i += 1;
                    return Ok("[]".to_owned());
                }
                Some(b']') => return Err("trailing comma"),
                Some(b'{') => {}
                _ => return Err("unknown type"),
            }
            let mut fields: Vec<String> = Vec::new();
            self.object(no_tab_or_newline, |s, key| {
                let value = match s.peek() {
                    Some(b'"') => canonical(&s.string()?),
                    Some(c) if c.is_ascii_digit() => s.number()?,
                    _ => return Err("unknown type"),
                };
                fields.push(format!("{}:{value}", canonical(&key)));
                Ok(())
            })?;
            entries.push(format!("{{{}}}", fields.join(",")));
            if self.after_member(b']')? {
                return Ok(format!("[{}]", entries.join(",")));
            }
        }
    }

    fn settings(&mut self, p1: &str, prefix: &str) -> Read<()> {
        let p1 = p1.to_owned();
        let prefix = prefix.to_owned();
        self.object(no_tab_or_newline, |s, key| {
            let name = format!("{prefix}{key}");
            match s.peek() {
                Some(b'"') => {
                    let text = s.string()?;
                    s.rows
                        .push(Row::new(&p1, &name, "", Kind::String, encode(&text)));
                }
                Some(b't' | b'f') => {
                    let word = s.boolean()?;
                    s.rows
                        .push(Row::new(&p1, &name, "", Kind::Bool, word.to_owned()));
                }
                Some(b'0'..=b'9') => {
                    let n = s.number()?;
                    s.rows.push(Row::new(&p1, &name, "", Kind::Number, n));
                }
                Some(b'n') => {
                    s.word("null")?;
                    s.rows
                        .push(Row::new(&p1, &name, "", Kind::Null, "null".to_owned()));
                }
                Some(b'[') => s.string_array(&p1, &name, false)?,
                Some(b'{')
                    if prefix.is_empty()
                        && ((p1 == "receipts" && key == "evidence") || p1 == "catalogs") =>
                {
                    s.rows
                        .push(Row::new(&p1, &key, "", Kind::Object, String::new()));
                    s.settings(&p1, &format!("{key}."))?;
                }
                _ => return Err("unexpected nesting"),
            }
            Ok(())
        })
    }

    fn agents(&mut self) -> Read<()> {
        self.object(no_tab_newline_or_dot, |s, role| {
            // Two settings stand beside the roles: how many failed launches move a coordinator,
            // and how long a destination that kept failing is left alone.
            if matches!(role.as_str(), "fallbackAfter" | "cooldownMinutes") {
                if !s.peek().is_some_and(|c| c.is_ascii_digit()) {
                    return Err("unknown type");
                }
                let n = s.number()?;
                s.rows
                    .push(Row::new(AGENTS_BLOCK, &role, "", Kind::Number, n));
                return Ok(());
            }
            if s.peek() != Some(b'{') {
                return Err("unexpected nesting");
            }
            s.rows.push(Row::new(
                AGENTS_BLOCK,
                &role,
                "",
                Kind::Object,
                String::new(),
            ));
            if role == "custom" {
                s.custom_workers()
            } else if role == "toolSelection" {
                s.tool_selection()
            } else if role == "cli" {
                s.cli_paths()
            } else {
                s.worker_role(&role)
            }
        })
    }

    /// Each host's CLI by full path, for a program kept off the usual place on PATH.
    fn cli_paths(&mut self) -> Read<()> {
        self.object(no_tab_newline_or_dot, |s, host| {
            if s.peek() != Some(b'"') {
                return Err("unknown type");
            }
            let text = s.string()?;
            s.rows.push(Row::new(
                AGENTS_BLOCK,
                &format!("cli.{host}"),
                "",
                Kind::String,
                encode(&text),
            ));
            Ok(())
        })
    }

    /// Each host's tool selection: whether it is on, and the tools its workers are started with.
    fn tool_selection(&mut self) -> Read<()> {
        self.object(no_tab_newline_or_dot, |s, host| {
            if s.peek() != Some(b'{') {
                return Err("unexpected nesting");
            }
            let at = format!("toolSelection.{host}");
            s.rows
                .push(Row::new(AGENTS_BLOCK, &at, "", Kind::Object, String::new()));
            s.object(no_tab_newline_or_dot, |s, key| {
                let name = format!("{at}.{key}");
                match (key.as_str(), s.peek()) {
                    ("enabled", Some(b't' | b'f')) => {
                        let word = s.boolean()?;
                        s.rows.push(Row::new(
                            AGENTS_BLOCK,
                            &name,
                            "",
                            Kind::Bool,
                            word.to_owned(),
                        ));
                    }
                    ("tools", Some(b'[')) => s.string_array(AGENTS_BLOCK, &name, false)?,
                    ("enabled" | "tools", _) => return Err("unknown type"),
                    _ => return Err("unexpected nesting"),
                }
                Ok(())
            })
        })
    }

    fn worker_role(&mut self, role: &str) -> Read<()> {
        let role = role.to_owned();
        self.object(no_tab_newline_or_dot, |s, key| {
            let name = format!("{role}.{key}");
            match s.peek() {
                Some(b'[') if key == "fallback" => {
                    let list = s.fallback()?;
                    s.rows
                        .push(Row::new(AGENTS_BLOCK, &name, "", Kind::Json, list));
                }
                _ if key == "fallback" => return Err("unknown type"),
                c if key == "waitMinutes" && role == "coordinator" => {
                    if !c.is_some_and(|c| c.is_ascii_digit()) {
                        return Err("unknown type");
                    }
                    let n = s.number()?;
                    s.rows
                        .push(Row::new(AGENTS_BLOCK, &name, "", Kind::Number, n));
                }
                Some(b'"') => {
                    let text = s.string()?;
                    s.rows.push(Row::new(
                        AGENTS_BLOCK,
                        &name,
                        "",
                        Kind::String,
                        encode(&text),
                    ));
                }
                Some(b'n') => {
                    s.word("null")?;
                    s.rows.push(Row::new(
                        AGENTS_BLOCK,
                        &name,
                        "",
                        Kind::Null,
                        "null".to_owned(),
                    ));
                }
                _ => return Err("unexpected nesting"),
            }
            Ok(())
        })
    }

    /// A fallback list of `{host, model, effort}` string objects, as compact JSON with sorted keys.
    fn fallback(&mut self) -> Read<String> {
        self.i += 1;
        self.skip_ws()?;
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok("[]".to_owned());
        }
        let mut entries: Vec<String> = Vec::new();
        let mut first = true;
        loop {
            self.skip_ws()?;
            match self.peek() {
                Some(b']') => {
                    if !first {
                        return Err("trailing comma");
                    }
                    self.i += 1;
                    return Ok(format!("[{}]", entries.join(",")));
                }
                Some(b'{') => {}
                _ => return Err("unknown type"),
            }
            entries.push(self.choice()?);
            first = false;
            if self.after_member(b']')? {
                return Ok(format!("[{}]", entries.join(",")));
            }
        }
    }

    fn choice(&mut self) -> Read<String> {
        let mut fields: Vec<(String, String)> = Vec::new();
        self.object(no_tab_or_newline, |s, key| {
            if s.peek() != Some(b'"') {
                return Err("unexpected nesting");
            }
            let value = canonical(&s.string()?);
            match fields.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value,
                None => fields.push((key, value)),
            }
            Ok(())
        })?;
        fields.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        let body: Vec<String> = fields
            .iter()
            .map(|(k, v)| format!("{}:{v}", canonical(k)))
            .collect();
        Ok(format!("{{{}}}", body.join(",")))
    }

    fn custom_workers(&mut self) -> Read<()> {
        let mut seen: Vec<String> = Vec::new();
        let check = |name: &str| {
            let usable = name
                .bytes()
                .next()
                .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            if !usable || seen.iter().any(|n| n == name) {
                return Err("unexpected nesting");
            }
            seen.push(name.to_owned());
            Ok(())
        };
        self.object(check, |s, name| {
            if s.peek() != Some(b'{') {
                return Err("unexpected nesting");
            }
            s.custom_worker(&name)
        })
    }

    fn custom_worker(&mut self, name: &str) -> Read<()> {
        let mut got = false;
        if self.src.get(self.i + 1..).is_some_and(|rest| {
            rest.iter()
                .find(|c| !matches!(c, b' ' | b'\t' | b'\n' | b'\r'))
                == Some(&b'}')
        }) {
            return Err("unknown type");
        }
        self.object(
            |_| Ok(()),
            |s, key| match key.as_str() {
                "command" => {
                    s.custom_command(name)?;
                    got = true;
                    Ok(())
                }
                "usage" => s.custom_usage(name),
                _ => Err("unexpected nesting"),
            },
        )?;
        if got {
            Ok(())
        } else {
            Err("unknown type")
        }
    }

    /// A custom worker's `command`: a string that is not empty.
    fn custom_command(&mut self, name: &str) -> Read<()> {
        if self.peek() != Some(b'"') {
            return Err("unexpected nesting");
        }
        let text = self.string()?;
        if text.is_empty() {
            return Err("unknown type");
        }
        let path = format!("custom.{name}.command");
        self.rows.push(Row::new(
            AGENTS_BLOCK,
            &path,
            "",
            Kind::String,
            encode(&text),
        ));
        Ok(())
    }

    /// A custom worker's `usage`: an object of the string fields a usage reading names.
    fn custom_usage(&mut self, name: &str) -> Read<()> {
        if self.peek() != Some(b'{') {
            return Err("unexpected nesting");
        }
        let usage_key = |key: &str| {
            if matches!(key, "format" | "inputTokens" | "outputTokens") {
                Ok(())
            } else {
                Err("unexpected nesting")
            }
        };
        self.object(usage_key, |s, key| {
            if s.peek() != Some(b'"') {
                return Err("unexpected nesting");
            }
            let text = s.string()?;
            let path = format!("custom.{name}.usage.{key}");
            s.rows.push(Row::new(
                AGENTS_BLOCK,
                &path,
                "",
                Kind::String,
                encode(&text),
            ));
            Ok(())
        })
    }
}

/// A string as JSON, with the escapes the shell reader writes and UTF-8 left as it is.
#[must_use]
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match crate::json::escaped(c) {
            Some(short) => out.push_str(short),
            None => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A string as canonical JSON: the same escapes, and every other control or non-ASCII character
/// as `\uXXXX` (a surrogate pair past the first plane).
#[must_use]
pub fn canonical(s: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        if let Some(short) = crate::json::escaped(c) {
            out.push_str(short);
        } else if (c as u32) < 32 || (c as u32) >= 128 {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                put!(out, "\\u{unit:04x}");
            }
        } else {
            out.push(c);
        }
    }
    out.push('"');
    out
}

/// The shift's rows laid over the shared ones, key by key: a value at the same path, or a whole
/// array at the same name, replaces the shared one. The shift's rows come first.
#[must_use]
pub fn overlay(run: &[Row], shared: &[Row]) -> Vec<Row> {
    use std::collections::HashSet;
    let arrays: HashSet<(&str, &str)> = run
        .iter()
        .filter(|r| r.kind == Kind::Array)
        .map(|r| (r.p1.as_str(), r.p2.as_str()))
        .collect();
    // A top-level array keeps its entries one level up, at (name, index): the whole of it is
    // every row under that name.
    let top_arrays: HashSet<&str> = run
        .iter()
        .filter(|r| r.kind == Kind::Array && r.p2.is_empty())
        .map(|r| r.p1.as_str())
        .collect();
    let values: HashSet<(&str, &str, &str)> = run
        .iter()
        .filter(|r| r.kind != Kind::Array)
        .map(|r| (r.p1.as_str(), r.p2.as_str(), r.p3.as_str()))
        .collect();
    let mut out = run.to_vec();
    out.extend(
        shared
            .iter()
            .filter(|r| !top_arrays.contains(r.p1.as_str()))
            .filter(|r| !arrays.contains(&(r.p1.as_str(), r.p2.as_str())))
            .filter(|r| !values.contains(&(r.p1.as_str(), r.p2.as_str(), r.p3.as_str())))
            .cloned(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reason(text: &str) -> &'static str {
        scan(text).expect_err("the document fails closed")
    }

    /// Windows PowerShell writes the mark before a file it is asked to save as UTF-8.
    #[test]
    fn a_file_saved_with_a_byte_order_mark_reads_the_same() {
        let rules = r#"{"stallMax": 3}"#;
        assert_eq!(scan(&format!("\u{feff}{rules}")), scan(rules));
    }

    #[test]
    fn the_retention_block_keeps_its_policies_and_path_lists() {
        let rows = scan(
            r#"{"retention": {"archiveDays": 30, "policies": [{"category": "receipts", "maxCount": 3}], "pin": ["archive/a"], "exclude": []}}"#,
        )
        .expect("reads");
        let find = |p2: &str, p3: &str| {
            rows.iter()
                .find(|r| r.p1 == "retention" && r.p2 == p2 && r.p3 == p3)
        };
        assert_eq!(
            find("policies", "").map(|r| (r.kind, r.value.as_str())),
            Some((Kind::Json, r#"[{"category":"receipts","maxCount":3}]"#))
        );
        assert_eq!(
            find("pin", "0").map(|r| r.value.as_str()),
            Some("\"archive/a\"")
        );
        assert_eq!(
            reason(r#"{"retention": {"policies": [{"maxAgeDays": 1.5}]}}"#),
            "unknown type"
        );
        assert_eq!(
            reason(r#"{"retention": {"policies": [{"scope": ["a"]}]}}"#),
            "unknown type"
        );
        assert_eq!(
            reason(r#"{"retention": {"archiveDays": "30"}}"#),
            "unexpected nesting"
        );
    }

    #[test]
    fn the_accepted_shape_reads_into_rows() {
        let rows = scan(
            r#"{"watchMinutes": 10, "on": true, "names": ["a", "b"], "shift": {"hours": null},
               "agents": {"coordinator": {"model": "opus", "fallback": [{"model": "x", "host": "é"}]}}}"#,
        )
        .expect("the document reads");
        let lines: Vec<String> = rows.iter().map(Row::line).collect();
        assert_eq!(
            lines,
            vec![
                "watchMinutes\t\t\tn\t10",
                "on\t\t\tb\ttrue",
                "names\t\t\ta\t",
                "names\t0\t\ts\t\"a\"",
                "names\t1\t\ts\t\"b\"",
                "shift\t\t\to\t",
                "shift\thours\t\tz\tnull",
                "agents\t\t\to\t",
                "agents\tcoordinator\t\to\t",
                "agents\tcoordinator.model\t\ts\t\"opus\"",
                "agents\tcoordinator.fallback\t\tj\t[{\"host\":\"\\u00e9\",\"model\":\"x\"}]",
            ]
        );
    }

    #[test]
    fn every_other_shape_fails_closed_with_its_reason() {
        assert_eq!(reason(""), "empty document");
        assert_eq!(reason("[]"), "not a JSON object");
        assert_eq!(reason("{\"a\": 1,}"), "trailing comma");
        assert_eq!(reason("{\"a\": 1 // x\n}"), "comment");
        assert_eq!(reason("{\"a\": 1.5}"), "unknown type");
        assert_eq!(reason("{\"a\": null}"), "unknown type");
        assert_eq!(reason("{\"a\": {}}"), "unexpected nesting");
        assert_eq!(reason("{\"a\": \"x"), "invalid string");
        assert_eq!(reason("{\"a\": 1"), "truncated JSON");
    }

    #[test]
    fn the_run_replaces_shared_values_and_whole_arrays() {
        let shared = scan(r#"{"a": 1, "list": ["x", "y"], "b": 2}"#).expect("reads");
        let run = scan(r#"{"a": 5, "list": ["z"]}"#).expect("reads");
        let lines: Vec<String> = overlay(&run, &shared).iter().map(Row::line).collect();
        assert_eq!(
            lines,
            vec![
                "a\t\t\tn\t5",
                "list\t\t\ta\t",
                "list\t0\t\ts\t\"z\"",
                "b\t\t\tn\t2"
            ]
        );
    }

    #[test]
    fn a_tool_selection_reads_into_rows_beside_the_roles() {
        let rows = scan(
            r#"{"agents": {"toolSelection": {"claude": {"enabled": true, "tools": ["Bash", "Skill"]}, "codex": {}}}}"#,
        )
        .expect("the document reads");
        let lines: Vec<String> = rows.iter().map(Row::line).collect();
        assert_eq!(
            lines,
            vec![
                "agents\t\t\to\t",
                "agents\ttoolSelection\t\to\t",
                "agents\ttoolSelection.claude\t\to\t",
                "agents\ttoolSelection.claude.enabled\t\tb\ttrue",
                "agents\ttoolSelection.claude.tools\t\ta\t",
                "agents\ttoolSelection.claude.tools\t0\ts\t\"Bash\"",
                "agents\ttoolSelection.claude.tools\t1\ts\t\"Skill\"",
                "agents\ttoolSelection.codex\t\to\t",
            ]
        );
    }

    #[test]
    fn a_tool_selection_of_any_other_shape_fails_closed_with_its_reason() {
        let selection =
            |inner: &str| reason(&format!(r#"{{"agents": {{"toolSelection": {inner}}}}}"#));
        assert_eq!(
            selection(r#"{"claude": {"enabled": "yes"}}"#),
            "unknown type"
        );
        assert_eq!(
            selection(r#"{"claude": {"tools": "Bash"}}"#),
            "unknown type"
        );
        assert_eq!(selection(r#"{"claude": {"tools": [1]}}"#), "unknown type");
        assert_eq!(
            selection(r#"{"claude": {"model": "opus"}}"#),
            "unexpected nesting"
        );
        assert_eq!(selection(r#"{"claude": true}"#), "unexpected nesting");
        assert_eq!(selection(r#"["claude"]"#), "unexpected nesting");
    }

    #[test]
    fn the_run_replaces_a_hosts_whole_tool_list() {
        let shared = scan(
            r#"{"agents": {"toolSelection": {"claude": {"enabled": false, "tools": ["Bash", "Read"]}}}}"#,
        )
        .expect("reads");
        let run = scan(r#"{"agents": {"toolSelection": {"claude": {"tools": ["Skill"]}}}}"#)
            .expect("reads");
        let lines: Vec<String> = overlay(&run, &shared)
            .iter()
            .filter(|r| r.p2.starts_with("toolSelection.claude."))
            .map(Row::line)
            .collect();
        assert_eq!(
            lines,
            vec![
                "agents\ttoolSelection.claude.tools\t\ta\t",
                "agents\ttoolSelection.claude.tools\t0\ts\t\"Skill\"",
                "agents\ttoolSelection.claude.enabled\t\tb\tfalse",
            ]
        );
    }
}
