//! The guard's checks that read only the command text: whether it names the lease, the one
//! literal append a parking-lot note is, which commands a restricted mode allows, and the text the
//! elevation patterns see. Paths on disk are the infrastructure's to resolve.

use std::sync::LazyLock;

use regex::Regex;

use crate::hardhat_heredoc::reduce_data_heredocs;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern compiles")
}

static NS_WORD: LazyLock<Regex> = LazyLock::new(|| re(r"\.nightshift([/[:space:];&]|$)"));
static CD_NS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(^|[;&|()[:space:]])(cd|pushd)[[:space:]]+([^;&|()[:space:]]*/)?\.nightshift/?([;&|()[:space:]]|$)",
    )
});
static LEASE_NAME: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(^|/)(\.shift-lease|\.mutex-scope)($|[^[:alnum:]_-])|(^|/)\.lease-lock\.d($|/)")
});
static DELETE_NS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(^|[;&|()[:space:]])(rm|rmdir|unlink|mv)[[:space:]]+([^;&|\n]*[[:space:]]+)?(\./)?\.nightshift/?([;&|()[:space:]]|$)",
    )
});
static FIND: LazyLock<Regex> = LazyLock::new(|| re(r"(^|[;&|[:space:]])find([[:space:]]|$)"));
static FIND_NS: LazyLock<Regex> =
    LazyLock::new(|| re(r"(^|[[:space:]])(\./)?\.nightshift/?([[:space:]]|$)"));
static FIND_ACT: LazyLock<Regex> =
    LazyLock::new(|| re(r"(^|[[:space:]])(-delete|-exec)([[:space:]]|$)"));

/// The command with escaped slashes and quotes taken out, the form the name checks read.
#[must_use]
pub fn normalize(cmd: &str) -> String {
    cmd.replace("\\/", "/").replace(['"', '\''], "")
}

/// Whether the command works inside `.nightshift`: by path, by `cd` or `pushd`, or because the
/// payload's working folder `cwd` is the state folder `ns`.
#[must_use]
pub fn in_state_dir(cmd: &str, cwd: &str, ns: &str) -> bool {
    if NS_WORD.is_match(cmd) || CD_NS.is_match(cmd) {
        return true;
    }
    if cwd.is_empty() || ns.is_empty() {
        return false;
    }
    let (c, n) = (cwd.trim_end_matches('/'), ns.trim_end_matches('/'));
    c == n || c.starts_with(&format!("{n}/"))
}

/// Whether the command names the lease or its mutex: by name, by a glob across the state or
/// runtime folder from inside it, or by deleting the state folder.
#[must_use]
pub fn lease_mentioned(cmd: &str, cwd: &str, ns: &str, run_rel: Option<&str>) -> bool {
    let normalized = cmd.replace("\\/", "/").replace(['"', '\''], "");
    if LEASE_NAME.is_match(&normalized) {
        return true;
    }
    if in_state_dir(&normalized, cwd, ns) {
        const GLOBS: &[&str] = &[
            ".shift-*",
            ".shift-?",
            ".shift-[",
            ".shift-{",
            ".shift-$",
            ".shift-`",
            ".lease-*",
            ".lease-?",
            ".lease-[",
            ".lease-{",
            ".lease-$",
            ".lease-`",
            ".mutex-*",
            ".mutex-?",
            ".mutex-[",
            ".mutex-{",
            ".mutex-$",
            ".mutex-`",
            ".nightshift/*",
            ".nightshift/.*",
            ".nightshift/.?",
        ];
        if GLOBS.iter().any(|g| normalized.contains(g)) {
            return true;
        }
        let braces = normalized.find('{').is_some_and(|at| {
            let after = &normalized[at..];
            ["shift-lease", "lease-lock", "mutex-scope"]
                .iter()
                .any(|w| after.contains(w))
        });
        if braces {
            return true;
        }
        if let Some(rel) = run_rel {
            if [format!("{rel}/*"), format!("{rel}/.*"), format!("{rel}/.?")]
                .iter()
                .any(|g| normalized.contains(g.as_str()))
            {
                return true;
            }
        }
    }
    if DELETE_NS.is_match(&normalized) {
        return true;
    }
    FIND.is_match(&normalized) && FIND_NS.is_match(&normalized) && FIND_ACT.is_match(&normalized)
}

/// Whether every segment that names the lease only lists or tests it. A pipe, a substitution or
/// an input redirection can carry the contents out, so those stay refused.
#[must_use]
pub fn lease_metadata_only(cmd: &str, cwd: &str, ns: &str, run_rel: Option<&str>) -> bool {
    let bare = cmd.replace("||", "");
    if bare.contains(['|', '`', '<']) || bare.contains("$(") {
        return false;
    }
    let split = re(r"&&|;|\|\|").replace_all(cmd, "\n").into_owned();
    let mut in_ns = false;
    for seg in split.lines() {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        let probe = if in_ns {
            format!(".nightshift/{seg}")
        } else {
            seg.to_owned()
        };
        if lease_mentioned(&probe, cwd, ns, run_rel) && !lists_or_tests(seg) {
            return false;
        }
        if (seg.starts_with("cd ") || seg.starts_with("pushd ")) && in_state_dir(seg, cwd, ns) {
            in_ns = true;
        }
    }
    true
}

/// Whether the segment's program only lists or tests a path.
fn lists_or_tests(seg: &str) -> bool {
    let program = seg.split_whitespace().next().unwrap_or("");
    let program = program.rsplit('/').next().unwrap_or("");
    matches!(
        program,
        "ls" | "stat" | "test" | "[" | "Get-ChildItem" | "Get-Item" | "Test-Path"
    )
}

/// What the operators of a would-be literal append counted.
#[derive(Default)]
struct Operators {
    appends: usize,
    extra_redir: usize,
    extras: usize,
    /// A `>>` just opened the target word.
    opened: bool,
    /// A `<<` or a separator just ended any target word.
    closed: bool,
}

/// The operator at `i`, counted; where the scan resumes, or `None` when `i` holds no operator.
fn append_operator(ops: &mut Operators, c: &[char], i: usize) -> Option<usize> {
    let next = c.get(i + 1).copied();
    match (c[i], next) {
        ('>', Some('>')) => {
            ops.appends += 1;
            ops.opened = true;
            let mut k = i + 2;
            while k < c.len() && matches!(c[k], ' ' | '\t') {
                k += 1;
            }
            Some(k)
        }
        ('>' | '<', _) if !(c[i] == '<' && next == Some('<')) => {
            ops.extra_redir += 1;
            Some(i + 1)
        }
        ('<', Some('<')) => {
            ops.closed = true;
            Some(i + 2)
        }
        ('|' | ';', _) => {
            ops.extras += 1;
            ops.closed = true;
            Some(i + 1)
        }
        ('&', _) => {
            ops.extras += 1;
            ops.closed = true;
            Some(if next == Some('&') { i + 2 } else { i + 1 })
        }
        _ => None,
    }
}

/// The target of a sole literal append (`echo … >> file`), or `None` for anything else:
/// substitutions, lists, pipes, extra redirections and globs keep their refusal.
#[must_use]
pub fn literal_append_target(s: &str) -> Option<String> {
    if !s.contains(">>") {
        return None;
    }
    let c: Vec<char> = s.chars().collect();
    let mut scan = AppendScan::new(&c);
    while scan.i < c.len() {
        scan.step()?;
    }
    scan.finish(s)
}

/// A left-to-right scan for a sole literal append. Each step returns `None` when the command
/// holds something that keeps its refusal.
struct AppendScan<'a> {
    c: &'a [char],
    i: usize,
    quote: Option<char>,
    ops: Operators,
    target: String,
    word: String,
    /// The scan is inside the append's target word.
    collecting: bool,
}

impl<'a> AppendScan<'a> {
    fn new(c: &'a [char]) -> Self {
        Self {
            c,
            i: 0,
            quote: None,
            ops: Operators::default(),
            target: String::new(),
            word: String::new(),
            collecting: false,
        }
    }

    /// One step from `i`: a quoted character, a quote, an operator or a plain character.
    fn step(&mut self) -> Option<()> {
        let ch = self.c[self.i];
        if let Some(q) = self.quote {
            return self.quoted(ch, q);
        }
        match ch {
            '\'' | '"' => return self.open_quote(ch),
            '$' | '`' | '(' => return None,
            _ => {}
        }
        if let Some(at) = append_operator(&mut self.ops, self.c, self.i) {
            self.after_operator(at);
        } else {
            self.plain(ch);
        }
        Some(())
    }

    /// A character inside a quote outside the target word: a `"` quote refuses substitutions.
    fn quoted(&mut self, ch: char, q: char) -> Option<()> {
        if ch == '\\' && q == '"' {
            self.i += 2;
            return Some(());
        }
        if ch == q {
            self.quote = None;
        } else if q == '"' && matches!(ch, '$' | '`') {
            return None;
        }
        self.i += 1;
        Some(())
    }

    /// A quote: inside the target word it quotes the whole target, elsewhere it opens a span.
    fn open_quote(&mut self, ch: char) -> Option<()> {
        self.i += 1;
        if !self.collecting {
            self.quote = Some(ch);
            return Some(());
        }
        while self.i < self.c.len() && self.c[self.i] != ch {
            if ch == '"' && matches!(self.c[self.i], '$' | '`') {
                return None;
            }
            self.word.push(self.c[self.i]);
            self.i += 1;
        }
        if self.i >= self.c.len() {
            return None;
        }
        self.target = std::mem::take(&mut self.word);
        self.collecting = false;
        self.i += 1;
        Some(())
    }

    /// After an operator: a `>>` starts the target word, a separator or `<<` ends it.
    fn after_operator(&mut self, at: usize) {
        if self.ops.opened {
            self.ops.opened = false;
            self.collecting = true;
            self.word.clear();
        }
        if self.ops.closed {
            self.ops.closed = false;
            self.collecting = false;
        }
        self.i = at;
    }

    /// A plain character: part of the target word, or the blank that ends it.
    fn plain(&mut self, ch: char) {
        if self.collecting {
            if !matches!(ch, ' ' | '\t' | '\n') {
                self.word.push(ch);
            } else if !self.word.is_empty() {
                self.target = std::mem::take(&mut self.word);
                self.collecting = false;
            }
        }
        self.i += 1;
    }

    /// The target once the scan ends: one append, no other operator, no glob, and a command
    /// that prints a literal.
    fn finish(self, s: &str) -> Option<String> {
        let ops = &self.ops;
        if self.quote.is_some() || ops.appends != 1 || ops.extra_redir != 0 || ops.extras != 0 {
            return None;
        }
        let target = if self.target.is_empty() {
            self.word
        } else {
            self.target
        };
        if target.is_empty() || target.contains(['*', '?', '[']) {
            return None;
        }
        let first = s.split_whitespace().next().unwrap_or("");
        let quoted_first = first.starts_with('\'') || first.starts_with('"');
        (matches!(first, "echo" | "printf" | "cat") || quoted_first).then_some(target)
    }
}

/// The command's words with quotes removed, as the guard splits them; `None` for an unclosed
/// quote.
#[must_use]
pub fn split_tokens(s: &str) -> Option<Vec<String>> {
    let (mut out, mut tok, mut quote) = (Vec::new(), String::new(), None::<char>);
    for c in s.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                tok.push(c);
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            c if c.is_whitespace() => {
                if !tok.is_empty() {
                    out.push(std::mem::take(&mut tok));
                }
            }
            c => tok.push(c),
        }
    }
    if quote.is_some() {
        return None;
    }
    if !tok.is_empty() {
        out.push(tok);
    }
    Some(out)
}

/// The git subcommand of `rest`, skipping the global options that take a value.
#[must_use]
pub fn git_subcommand(rest: &str) -> Option<String> {
    let mut skip = false;
    for arg in rest.split_whitespace() {
        if skip {
            skip = false;
            continue;
        }
        match arg {
            "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" => skip = true,
            a if a.starts_with('-') => {}
            a => return Some(a.to_owned()),
        }
    }
    None
}

/// Whether a restricted mode (`wrapup` at a spent hard budget, `plan` in the plan room) allows
/// this command: only commands that read, and in wrap-up `git add` and `git commit`.
#[must_use]
pub fn command_allowed(cmd: &str, mode: &str) -> bool {
    if cmd.contains("$(") || cmd.contains('`') || cmd.contains("<(") || cmd.contains(">(") {
        return false;
    }
    let cmd = re(r"[0-9]*>&[0-9]+").replace_all(cmd, "");
    let cmd = re(r"&?[0-9]*>{1,2}[[:space:]]*/dev/null").replace_all(&cmd, "");
    if cmd.contains('>') {
        return false;
    }
    let split = re(r"(\|\||&&|[;|&])").replace_all(&cmd, "\n").into_owned();
    split
        .lines()
        .map(str::trim)
        .filter(|seg| !seg.is_empty())
        .all(|seg| segment_allowed(seg, mode))
}

/// Whether `cmd` is made only of commands that read or print, each called by its plain name, and
/// written so that no shell runs or writes anything else for it: without an assignment, a variable,
/// a group, a block, a substitution, a here-document or a comment.
#[must_use]
pub fn only_reads(cmd: &str) -> bool {
    // The shells of Windows disagree on what quotes, so there a sign in quotes counts as a sign.
    if cfg!(windows) {
        runs_readers(&with_every_sign(cmd))
    } else {
        without_quotes(cmd).is_some_and(|cmd| runs_readers(&cmd))
    }
}

/// [`only_reads`] of a command whose quotes are gone.
fn runs_readers(cmd: &str) -> bool {
    !cmd.contains(['(', '{', '$', '`', '#'])
        && !cmd.contains("<<")
        && !re(r"(^|[;|&\n])[[:space:]]*[A-Za-z_][A-Za-z0-9_]*=").is_match(cmd)
        && command_allowed(cmd, ONLY_READS)
}

/// `cmd` without the marks any shell quotes or escapes with, and with every sign they held.
fn with_every_sign(cmd: &str) -> String {
    cmd.replace(
        |c| matches!(c, '"' | '\'' | '\\' | '^' | '\u{2018}'..='\u{201F}'),
        "",
    )
}

/// The mode of a command judged by itself: nothing but reading, whatever the shift is at.
const ONLY_READS: &str = "read";

/// `cmd` as a POSIX shell acts on it: its quotes gone, and each space or sign they held a plain
/// `_`. `None` where the quotes alone do not tell: one left open, one escaped, a line that goes on
/// in the next, a here-document, a comment, or a variable or substitution outside single quotes.
fn without_quotes(cmd: &str) -> Option<String> {
    let plain = |c: char| {
        let sign = c.is_whitespace() || "|;&<>(){}$`#'\"\\".contains(c);
        if sign {
            '_'
        } else {
            c
        }
    };
    let (mut out, mut quote) = (String::new(), None::<char>);
    let mut rest = cmd.chars().peekable();
    while let Some(c) = rest.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('\''), c) => out.push(plain(c)),
            (_, '$' | '`') => return None,
            (_, '\\') => match rest.next()? {
                '\'' | '"' | '\n' | '$' | '`' => return None,
                next => out.push(plain(next)),
            },
            (Some(_), c) => out.push(plain(c)),
            (None, '\'' | '"') => quote = Some(c),
            (None, '#') => return None,
            (None, '<') if rest.peek() == Some(&'<') => return None,
            (None, c) => out.push(c),
        }
    }
    quote.is_none().then_some(out)
}

/// Whether `rest` holds one of the options `long`, however far it is shortened, or a cluster of
/// short ones with one of `short`.
fn has_option(rest: &str, short: &[char], long: &[&str]) -> bool {
    let rest = rest.replace(['"', '\'', '\\'], "");
    let found = rest.split_whitespace().any(|word| {
        if let Some(name) = word.strip_prefix("--") {
            let name = name.split('=').next().unwrap_or("");
            return !name.is_empty() && long.iter().any(|l| l.starts_with(name));
        }
        word.strip_prefix('-')
            .is_some_and(|cluster| cluster.contains(short))
    });
    found
}

/// Whether one list segment, leading assignments dropped, runs a command the mode allows.
fn segment_allowed(seg: &str, mode: &str) -> bool {
    let assignment = re(r"^[A-Za-z_][A-Za-z0-9_]*=[^[:space:]]*[[:space:]]+");
    let mut seg = seg.to_owned();
    while let Some(m) = assignment.find(&seg) {
        seg = seg[m.end()..].to_owned();
    }
    let (word, rest) = command_word(&seg);
    let rest = rest.trim_start();
    program_allowed(&word, rest, mode)
}

/// The segment's command word, unquoted, and the text after it.
fn command_word(seg: &str) -> (String, String) {
    if seg.starts_with(['"', '\'']) {
        let q = seg.chars().next().unwrap_or('"');
        let inner = &seg[1..];
        let w = inner.split(q).next().unwrap_or("").to_owned();
        let rest = seg.get(w.len() + 2..).unwrap_or("").to_owned();
        return (w, rest);
    }
    match seg.split_once(char::is_whitespace) {
        Some((w, r)) => (w.to_owned(), r.to_owned()),
        None => (seg.to_owned(), String::new()),
    }
}

/// Whether the program `word`, given the arguments `rest`, only reads.
fn program_allowed(word: &str, rest: &str, mode: &str) -> bool {
    let padded = format!(" {rest} ");
    let base = word.rsplit('/').next().unwrap_or("");
    // A program named by its path may be any program under a known name.
    if mode == ONLY_READS && (word.contains(['/', '\\']) || base == "ns") {
        return false;
    }
    match base {
        "cat" | "head" | "tail" | "wc" | "grep" | "egrep" | "fgrep" | "ls" | "stat" | "du"
        | "df" | "pwd" | "cd" | "echo" | "printf" | "true" | "false" | "test" | "[" | "which"
        | "type" | "basename" | "dirname" | "realpath" | "readlink" | "cut" | "tr" | "nl"
        | "column" | "diff" | "cmp" | "comm" | "jq" => true,
        "sort" => {
            !has_option(rest, &['o'], &["output", "compress-program"])
                && !padded.to_ascii_lowercase().contains(" /o")
        }
        "tree" => !has_option(rest, &['o'], &["output"]),
        "file" => !has_option(rest, &['C'], &["compile"]),
        "ag" => !has_option(rest, &[], &["pager"]),
        "rg" => !has_option(rest, &[], &["pre", "hostname-bin"]),
        "date" => !padded.contains(" -s") && !padded.contains(" --set"),
        "find" => ![" -delete", " -exec", " -ok", " -fprint", " -fls"]
            .iter()
            .any(|o| padded.contains(o)),
        "git" => git_allowed(rest, &padded, mode),
        "ns" => {
            (word.ends_with("/runtime/ns") || word == "ns")
                && matches!(
                    rest.split_whitespace().next().unwrap_or(""),
                    "bind" | "path" | "punch-list" | "status" | "doctor" | "help"
                )
        }
        _ => false,
    }
}

/// Whether a git command only reads, or in wrap-up adds or commits.
fn git_allowed(rest: &str, padded: &str, mode: &str) -> bool {
    let subcommand = git_subcommand(rest);
    // `git grep` hands what it finds to the program this option names.
    let pager =
        subcommand.as_deref() == Some("grep") && has_option(rest, &['O'], &["open-files-in-pager"]);
    if pager || has_option(rest, &[], &["output", "ext-diff"]) {
        return false;
    }
    match subcommand.as_deref() {
        Some(
            "status" | "diff" | "log" | "show" | "rev-parse" | "ls-files" | "grep" | "blame"
            | "describe",
        ) => ![
            "--output",
            "--ext-diff",
            "--textconv",
            "--no-index",
            "--exec-path",
            "--config-env",
            " -c ",
        ]
        .iter()
        .any(|o| padded.contains(o)),
        Some("add" | "commit") => mode == "wrapup",
        _ => false,
    }
}

/// One line with the literal arguments of a command that prints or searches dropped:
/// substitutions and redirections stay, and a later command after a separator is itself again.
fn mask_data_line(line: &str) -> String {
    let Some(tokens) = split_tokens(line).filter(|t| !t.is_empty()) else {
        return line.to_owned();
    };
    let mut mask = DataMask::default();
    for tok in tokens {
        mask.push(tok);
    }
    mask.out.join(" ")
}

/// The words a masked line keeps, and where the scan stands.
#[derive(Default)]
struct DataMask {
    out: Vec<String>,
    /// The words that follow are a printing or searching command's literal arguments.
    data: bool,
    /// The word that follows is a redirection's target.
    redir: bool,
}

impl DataMask {
    /// Keeps or drops one word.
    fn push(&mut self, tok: String) {
        if matches!(tok.as_str(), "|" | "||" | ";" | "&&" | "&") {
            self.data = false;
            self.redir = false;
        } else if self.redir {
            self.redir = false;
        } else if matches!(tok.as_str(), ">" | ">>" | "<" | "<<" | "<<-") {
            self.redir = true;
        } else if self.data {
            if tok.contains("$(") || tok.contains('`') {
                self.out.push(tok);
            }
            return;
        } else if !tok.contains('=') {
            let base = tok.rsplit('/').next().unwrap_or("");
            self.data = matches!(base, "echo" | "printf" | "grep" | "rg" | "egrep" | "fgrep");
        }
        self.out.push(tok);
    }
}

fn mask_data_words(input: &str) -> String {
    let mut lines: Vec<&str> = input.split('\n').collect();
    if input.ends_with('\n') {
        lines.pop();
    }
    let mut s = lines
        .iter()
        .map(|l| mask_data_line(l))
        .collect::<Vec<_>>()
        .join("\n");
    if input.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// The text the elevation patterns see: data bodies and data arguments removed, project installs
/// (`uv pip`, a venv's pip) renamed so a global-install pattern cannot claim them.
#[must_use]
pub fn elevation_prepare(cmd: &str) -> String {
    let text = mask_data_words(&reduce_data_heredocs(cmd));
    let text = re(r"(^|[;&|(\s])(\./)?(\.venv|venv)/bin/python[0-9.]*\s+-m\s+pip3?")
        .replace_all(&text, "${1}nsvenv");
    let text = re(r"(^|[;&|(\s])(\./)?(\.venv|venv)/bin/pip3?").replace_all(&text, "${1}nsvenv");
    re(r"(^|[;&|(\s])uv\s+pip3?")
        .replace_all(&text, "${1}uv-tool")
        .into_owned()
}

/// The text with container payloads cut to their verb: what runs inside `run` or `exec` is the
/// containers category's business, and reaches no other category.
#[must_use]
pub fn elevation_without_payload(text: &str) -> String {
    let t = re(r"(docker|podman|nerdctl)\s+(run|exec)\s[^;&|]*").replace_all(text, "$1 $2");
    let t = re(r"docker\s+compose\s+(run|exec)\s[^;&|]*").replace_all(&t, "docker compose $1");
    re(r"docker-compose\s+(run|exec)\s[^;&|]*")
        .replace_all(&t, "docker-compose $1")
        .into_owned()
}

/// A simple quoted payload after `eval` or a shell `-c`: one pair of quotes, no nested parser.
#[must_use]
pub fn elevation_inner(s: &str) -> Option<String> {
    if !re(r"(^|[;&|()\s])(eval|[A-Za-z0-9./_-]*sh\s+-[a-zA-Z]*c)\s").is_match(s) {
        return None;
    }
    [
        r"^.*eval\s+'([^']*)'.*$",
        r#"^.*eval\s+"([^"]*)".*$"#,
        r"^.*[A-Za-z0-9./_-]*sh\s+-[a-zA-Z]*c\s+'([^']*)'.*$",
        r#"^.*[A-Za-z0-9./_-]*sh\s+-[a-zA-Z]*c\s+"([^"]*)".*$"#,
    ]
    .iter()
    .find_map(|p| {
        re(&format!("(?s){p}"))
            .captures(s)
            .map(|c| c[1].to_owned())
            .filter(|i| !i.is_empty())
    })
}

/// A command as an exact-plan allowance stores it: whitespace runs to one space, trimmed.
#[must_use]
pub fn normalize_command(cmd: &str) -> String {
    cmd.split(['\t', '\n', '\u{b}', '\u{c}', '\r', ' '])
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_sole_literal_append_names_its_target() {
        assert_eq!(
            literal_append_target("echo 'a note' >> lot.md").as_deref(),
            Some("lot.md")
        );
        assert_eq!(literal_append_target("echo x >> a; rm b"), None);
        assert_eq!(literal_append_target("echo $(id) >> a"), None);
        assert_eq!(literal_append_target("ls >> a"), None);
    }

    #[test]
    fn wrap_up_allows_reading_and_committing_only() {
        assert!(command_allowed("git status && cat x 2>/dev/null", "wrapup"));
        assert!(command_allowed("git add -A && git commit -m wip", "wrapup"));
        assert!(!command_allowed("git commit -m x", "plan"));
        assert!(!command_allowed("rm -rf build", "wrapup"));
        assert!(!command_allowed("echo x > f", "wrapup"));
        for reads in [
            "rg --files -g '.nightshift/**' | head -40",
            "ls -la .nightshift/* && cat .nightshift/runtime/plan-room",
            "git log --oneline -5 -- .nightshift; git diff --stat",
            "sort -k2 -u names.txt",
        ] {
            assert!(only_reads(reads), "{reads}");
        }
        #[cfg(not(windows))]
        for reads in [
            "rg -n \"plan-room|plan_room\" .nightshift 2>&1 | head",
            "grep -rnE '(runtime|$HOME)/plan-(room|exit)' .nightshift --include='*.{md,json}'",
        ] {
            assert!(only_reads(reads), "{reads}");
        }
        for more in [
            "cat x | tee .nightshift/runtime/plan-room",
            "sort -uo .nightshift/runtime/plan-room x",
            "sort x --outp=.nightshift/runtime/plan-room",
            "sort x --out\"put\"=.nightshift/runtime/plan-room",
            "sort --compress-program=./x.sh y",
            "sort x /O .nightshift/runtime/plan-room",
            "tree -ao .nightshift/runtime/plan-room",
            "git diff --outpu=.nightshift/runtime/plan-room",
            "git grep -nO./x.sh word",
            "git grep --open-files=./x.sh word",
            "cat =(rm .nightshift/runtime/plan-room)",
            "ls | sort { rm .nightshift/runtime/plan-room }",
            "O=-o; sort $O .nightshift/runtime/plan-room x",
            "GIT_PAGER=./x.sh git log",
            "find .nightshift -name 'plan-*' -delete",
            "cat x\nrm .nightshift/runtime/plan-room",
            "./cat .nightshift/runtime/plan-room",
            "r''m .nightshift/runtime/plan-room",
            "find .nightshift -dele'te'",
            "rg --p\"re\" ./x.sh word",
            "cat <<A\n'\nA\nrm .nightshift/runtime/plan-room\ncat '",
            "cat x # it's\nrm .nightshift/runtime/plan-room\ncat 's",
            "cat \"a\\\"; rm .nightshift/runtime/plan-room; cat \\\"\"",
            "cat \"$(rm .nightshift/runtime/plan-room)\"",
        ] {
            assert!(!only_reads(more), "{more}");
            assert!(!runs_readers(&with_every_sign(more)), "{more}");
        }
        assert!(without_quotes("cat 'x").is_none(), "a quote left open");
    }

    #[test]
    fn the_lease_is_named_by_name_glob_or_state_folder_delete() {
        assert!(lease_mentioned(
            "cat .nightshift/runs/a/run/.shift-lease",
            "",
            "",
            None
        ));
        assert!(lease_mentioned("rm -rf .nightshift", "", "", None));
        assert!(!lease_mentioned("cat README.md", "", "", None));
        assert!(lease_metadata_only(
            "ls -la .nightshift/run/.shift-lease",
            "",
            "",
            None
        ));
        assert!(!lease_metadata_only(
            "cat .nightshift/run/.shift-lease | x",
            "",
            "",
            None
        ));
    }
}
