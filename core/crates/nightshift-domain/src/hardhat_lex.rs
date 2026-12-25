//! The guard's command reader: the paths one shell command writes, deletes, moves or replaces.
//! Redirection targets, and the paths given to the writing verbs (`rm`, `mv`, `cp`, `tee`,
//! `sed -i`, the `PowerShell` cmdlets); a nested shell `-c` script, `eval` and a command
//! substitution are commands of their own, read to a depth that stops a loop. Quoted text stays one
//! word, so a note that says "deadline" is not a path, and heredoc bodies are data.

/// How deep nested scripts are read before only their path-shaped words are kept.
const MAX_DEPTH: usize = 4;

/// Verbs that take paths they write.
const PATH_VERBS: &[&str] = &[
    "rm",
    "rmdir",
    "unlink",
    "mv",
    "cp",
    "tee",
    "touch",
    "truncate",
    "ln",
    "Remove-Item",
    "Move-Item",
    "Rename-Item",
    "Copy-Item",
    "New-Item",
    "Clear-Content",
    "del",
    "erase",
];
/// Cmdlets that write content to a path.
const CONTENT_VERBS: &[&str] = &["Set-Content", "Add-Content", "Out-File"];
/// Shells whose `-c` script is a command of its own.
const SHELLS: &[&str] = &[
    "bash",
    "sh",
    "dash",
    "zsh",
    "ksh",
    "ash",
    "eval",
    "pwsh",
    "powershell",
];
/// Interpreters whose inline script names paths.
const INTERPRETERS: &[&str] = &["python", "python3", "node", "ruby", "perl", "php"];

/// The paths one command acts on.
#[derive(Debug, Default, PartialEq, Eq)]
struct Touched {
    /// Every path it writes, deletes, moves or replaces.
    written: Vec<String>,
    /// Of those, the ones it takes away with everything in them.
    taken: Vec<String>,
}

/// The options of `sed` that take no value.
const SED_FLAGS: &str = "nErsuz";

/// The path-shaped pieces of an interpreter script: a word with a slash or backslash. A word
/// with neither is prose.
#[must_use]
pub fn named_paths(s: &str) -> Vec<String> {
    s.chars()
        .map(|c| if "\"'`()[]{},;".contains(c) { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .filter(|t| t.contains('/') || t.contains('\\'))
        .map(str::to_owned)
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Paths,
    Content,
    Sed,
    Shell,
    Other,
}

fn mode_of(base: &str) -> Option<Mode> {
    if PATH_VERBS.contains(&base) {
        Some(Mode::Paths)
    } else if CONTENT_VERBS.contains(&base) {
        Some(Mode::Content)
    } else if base == "sed" {
        Some(Mode::Sed)
    } else if SHELLS.contains(&base) {
        Some(Mode::Shell)
    } else if INTERPRETERS.contains(&base) {
        Some(Mode::Other)
    } else {
        None
    }
}

/// What the next word is to the option just read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    /// An ordinary word.
    Word,
    /// An option's value that names no path.
    Skip,
    /// An option's value that is a path or a script.
    Take,
}

/// Reading one writing command's words after its verb.
struct Verb<'a> {
    mode: Mode,
    base: String,
    depth: usize,
    out: &'a mut Touched,
    next: Next,
    inplace: bool,
    /// Whether the word that names the target, or the program of `sed`, was read.
    seen: bool,
    /// The files `sed` reads, until an option says it writes them.
    sed_files: Vec<String>,
}

impl Verb<'_> {
    fn word(&mut self, w: &str) {
        match std::mem::replace(&mut self.next, Next::Word) {
            Next::Skip => return,
            Next::Take => {
                self.take_value(w);
                return;
            }
            Next::Word => {}
        }
        match self.mode {
            Mode::Paths => self.path_word(w),
            Mode::Content => self.content_word(w),
            Mode::Sed => self.sed_word(w),
            Mode::Shell => self.shell_word(w),
            Mode::Other => match w {
                "-c" | "-e" | "--command" | "-Command" | "--eval" => self.next = Next::Take,
                t if t.starts_with('-') => {}
                _ => self.out.written.push(w.to_owned()),
            },
        }
    }

    /// A word of a content writer: the first plain word is the target.
    fn content_word(&mut self, w: &str) {
        match w {
            "-Value" | "--Value" | "-InputObject" | "--InputObject" => self.next = Next::Skip,
            "-Path" | "--Path" | "-LiteralPath" | "--LiteralPath" | "-FilePath" | "--FilePath" => {
                self.next = Next::Take;
            }
            t if t.starts_with('-') => {}
            _ => {
                if !self.seen {
                    self.out.written.push(w.to_owned());
                    self.seen = true;
                }
            }
        }
    }

    /// A word of `sed`: the first plain word is the program, unless an option gave one, and with
    /// in-place editing on every other is a target.
    fn sed_word(&mut self, w: &str) {
        if let Some(long) = w.strip_prefix("--") {
            let (name, value) = long.split_once('=').unwrap_or((long, ""));
            match name {
                "in-place" => self.inplace = true,
                "expression" | "file" => self.sed_script(value),
                _ => {}
            }
        } else if let Some(short) = w.strip_prefix('-') {
            let rest = short.trim_start_matches(|c| SED_FLAGS.contains(c));
            let mut rest = rest.chars();
            match rest.next() {
                // What follows in the word is the ending of the copy it keeps.
                Some('i' | 'I') => self.inplace = true,
                Some('e' | 'f') => self.sed_script(rest.as_str()),
                _ => {}
            }
        } else if self.seen {
            self.sed_files.push(w.to_owned());
        } else if !(w.is_empty() || w.starts_with('.') && !w.contains(['/', '\\'])) {
            // An empty word, or one like `.bak`, is the ending the `-i` of macOS takes apart.
            self.seen = true;
        }
        if self.inplace {
            self.out.written.append(&mut self.sed_files);
        }
    }

    /// An option gave the program: `value` of its own word, or the next word.
    fn sed_script(&mut self, value: &str) {
        self.seen = true;
        if value.is_empty() {
            self.next = Next::Skip;
        }
    }

    /// A word of a shell: a command option's value is read as a command, `eval`'s words too.
    fn shell_word(&mut self, w: &str) {
        match w {
            "-c" | "-e" | "--command" | "-Command" | "--eval" => self.next = Next::Take,
            t if is_command_flag_cluster(t) => self.next = Next::Take,
            t if t.starts_with('-') => {}
            _ => {
                if self.base == "eval" {
                    write_targets_at(w, self.depth + 1, self.out);
                } else {
                    self.out.written.push(w.to_owned());
                }
            }
        }
    }

    fn take_value(&mut self, w: &str) {
        match self.mode {
            Mode::Shell => write_targets_at(w, self.depth + 1, self.out),
            Mode::Other => self.out.written.extend(named_paths(w)),
            _ => self.out.written.push(w.to_owned()),
        }
    }

    fn path_word(&mut self, w: &str) {
        let copies = matches!(self.base.as_str(), "cp" | "mv" | "ln");
        match w {
            "--" => {}
            t if t.starts_with("--target-directory=") => {
                self.out
                    .written
                    .push(t.split_once('=').map_or("", |(_, v)| v).to_owned());
            }
            "--target-directory" | "-t" if copies => self.next = Next::Take,
            t if takes_value(&self.base, t) => self.next = Next::Skip,
            t if t.starts_with('-') => {}
            _ => self.out.written.push(w.to_owned()),
        }
    }
}

/// Whether the word after the option `option` of the path verb `base` is its value, and no path
/// the verb writes. The same letter may be a plain switch of another verb, as in `rm -r`.
fn takes_value(base: &str, option: &str) -> bool {
    match base {
        "cp" | "mv" | "ln" => matches!(option, "-S" | "--suffix"),
        "touch" => matches!(
            option,
            "-d" | "--date" | "-r" | "--reference" | "--time" | "-t"
        ),
        "truncate" => matches!(option, "-r" | "--reference" | "-s" | "--size"),
        _ => false,
    }
}

/// Whether `t` matches `-[a-zA-Z]*c*`: a letter after the dash, then a `c` somewhere after it.
fn is_command_flag_cluster(t: &str) -> bool {
    t.starts_with('-')
        && t[1..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        && t.get(2..).is_some_and(|r| r.contains('c'))
}

/// The paths the verb `base` takes away with everything in them, of the words it is given: what
/// `rm` deletes with its folders, and what `mv` moves to another place.
fn taken_away(base: &str, words: &[String]) -> Vec<String> {
    let option = |w: &String| w.starts_with('-');
    let recursive = |w: &String| match base {
        "rm" => w == "--recursive" || (option(w) && !w.starts_with("--") && w.contains(['r', 'R'])),
        _ => w.to_ascii_lowercase().starts_with("-r"),
    };
    let into = words
        .iter()
        .position(|w| matches!(w.as_str(), "-t" | "--target-directory"))
        .map(|at| at + 1);
    let mut plain: Vec<String> = words
        .iter()
        .enumerate()
        .filter(|(at, w)| !option(w) && Some(*at) != into)
        .map(|(_, w)| w.clone())
        .collect();
    match base {
        "rm" | "Remove-Item" if words.iter().any(recursive) => plain,
        "mv" | "Move-Item" | "Rename-Item" => {
            // The last word is where the others go, unless an option says so.
            if into.is_none() && !words.iter().any(|w| w.starts_with("--target-directory=")) {
                plain.pop();
            }
            plain
        }
        _ => Vec::new(),
    }
}

/// The paths one simple command, given as its words, acts on.
fn command_targets(depth: usize, words: &[String], out: &mut Touched) {
    let assignment = |w: &&String| {
        w.chars()
            .next()
            .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
            && w.split_once('=').is_some_and(|(name, _)| {
                name.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            })
    };
    let i = words.iter().take_while(assignment).count();
    let Some(verb) = words.get(i) else {
        return;
    };
    let base = verb.rsplit('/').next().unwrap_or("").to_owned();
    let mode = mode_of(&base);
    if i + 1 == words.len() {
        // A lone word that is no writing verb is the target a file tool names.
        if mode.is_none() {
            out.written.push(verb.clone());
        }
        return;
    }
    let Some(mode) = mode else {
        return;
    };
    out.taken.extend(taken_away(&base, &words[i + 1..]));
    let mut reader = Verb {
        mode,
        base,
        depth,
        out,
        next: Next::Word,
        inplace: false,
        seen: false,
        sed_files: Vec::new(),
    };
    for w in &words[i + 1..] {
        reader.word(w);
    }
}

/// The word under construction and what it is for: a redirection's target (`1`), an input
/// redirection's operand to drop (`2`), or an ordinary word (`0`).
struct Scan<'a> {
    depth: usize,
    out: &'a mut Touched,
    words: Vec<String>,
    tok: String,
    redir: u8,
}

impl Scan<'_> {
    fn commit(&mut self) {
        if self.tok.is_empty() {
            return;
        }
        let tok = std::mem::take(&mut self.tok);
        match self.redir {
            1 => self.out.written.push(tok),
            2 => {}
            _ => self.words.push(tok),
        }
        self.redir = 0;
    }

    fn end_command(&mut self) {
        self.commit();
        let words = std::mem::take(&mut self.words);
        command_targets(self.depth, &words, self.out);
    }
}

fn fd_word(t: &str) -> bool {
    !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())
}

/// From index `i`, read a `$(...)` body whose opening was consumed, and read it as a command.
/// Returns where the scan resumes.
fn take_substitution(s: &[char], mut i: usize, depth: usize, out: &mut Touched) -> usize {
    let (mut nest, mut quote, mut inner) = (1_usize, None::<char>, String::new());
    while i < s.len() && nest > 0 {
        let c = s[i];
        if let Some(q) = quote {
            let (at, closed) = quoted_in_substitution(s, i, q, &mut inner);
            if closed {
                quote = None;
            }
            i = at;
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '(' => nest += 1,
            ')' => nest -= 1,
            _ => {}
        }
        if c != ')' || nest > 0 {
            inner.push(c);
        }
        i += 1;
    }
    if !inner.is_empty() {
        write_targets_at(&inner, depth + 1, out);
    }
    i
}

/// One character inside quotes `q` within a substitution body, kept in `inner`: where the scan
/// resumes and whether the quote closed.
fn quoted_in_substitution(s: &[char], i: usize, q: char, inner: &mut String) -> (usize, bool) {
    let c = s[i];
    inner.push(c);
    if c == '\\' && q == '"' {
        let Some(&next) = s.get(i + 1) else {
            return (i + 1, false);
        };
        inner.push(next);
        return (i + 2, false);
    }
    (i + 1, c == q)
}

/// From index `i`, read a backtick body whose opening was consumed, and read it as a command.
fn take_backtick(s: &[char], mut i: usize, depth: usize, out: &mut Touched) -> usize {
    let mut inner = String::new();
    while i < s.len() {
        let c = s[i];
        i += 1;
        if c == '`' {
            break;
        }
        inner.push(c);
    }
    if !inner.is_empty() {
        write_targets_at(&inner, depth + 1, out);
    }
    i
}

/// One character inside quotes `q`; returns where the scan resumes, and whether the quote closed.
fn quoted(scan: &mut Scan<'_>, s: &[char], i: usize, q: char) -> (usize, bool) {
    let c = s[i];
    if c == q {
        return (i + 1, true);
    }
    if q == '"' && c == '\\' {
        if let Some(next) = s.get(i + 1) {
            scan.tok.push(*next);
        }
        return (i + 2, false);
    }
    if q == '"' && c == '$' && s.get(i + 1) == Some(&'(') {
        return (take_substitution(s, i + 2, scan.depth, scan.out), false);
    }
    if q == '"' && c == '`' {
        return (take_backtick(s, i + 1, scan.depth, scan.out), false);
    }
    scan.tok.push(c);
    (i + 1, false)
}

/// A redirection operator at `i`; returns where the scan resumes.
fn redirection(scan: &mut Scan<'_>, s: &[char], mut i: usize) -> usize {
    let c = s[i];
    if fd_word(&scan.tok) {
        scan.tok.clear();
    } else {
        scan.commit();
    }
    i += 1;
    if c == '>' {
        if s.get(i) == Some(&'>') {
            i += 1;
        }
        if s.get(i) == Some(&'|') {
            i += 1;
        }
        scan.redir = 1;
    } else {
        if s.get(i) == Some(&'<') {
            i += 1;
            if s.get(i) == Some(&'-') {
                i += 1;
            }
        }
        scan.redir = 2;
    }
    i
}

const PATCH_HEADS: [&str; 4] = [
    "*** Add File: ",
    "*** Update File: ",
    "*** Delete File: ",
    "*** Move to: ",
];

/// The paths `input`, read at `depth`, acts on.
fn write_targets_at(input: &str, depth: usize, out: &mut Touched) {
    if depth >= MAX_DEPTH {
        out.written.extend(named_paths(input));
        return;
    }
    if input.is_empty() {
        return;
    }
    if PATCH_HEADS.iter().any(|h| input.starts_with(h)) {
        out.written
            .push(input.split_once(": ").map_or("", |(_, p)| p).to_owned());
        return;
    }
    let reduced: Vec<char> = crate::hardhat_heredoc::reduce_data_heredocs(input)
        .chars()
        .collect();
    let mut scan = Scan {
        depth,
        out,
        words: Vec::new(),
        tok: String::new(),
        redir: 0,
    };
    let mut quote: Option<char> = None;
    let mut i = 0;
    while i < reduced.len() {
        let c = reduced[i];
        if let Some(q) = quote {
            let (next, closed) = quoted(&mut scan, &reduced, i, q);
            if closed {
                quote = None;
            }
            i = next;
            continue;
        }
        if c == '\'' || c == '"' {
            quote = Some(c);
            i += 1;
            continue;
        }
        i = plain(&mut scan, &reduced, i);
    }
    scan.end_command();
}

/// One character outside quotes; returns where the scan resumes.
fn plain(scan: &mut Scan<'_>, s: &[char], i: usize) -> usize {
    let c = s[i];
    let at = |k: usize| s.get(k).copied();
    match c {
        ' ' | '\t' | '{' | '}' => {
            scan.commit();
            i + 1
        }
        '\n' | '\r' => {
            scan.end_command();
            if c == '\r' && at(i + 1) == Some('\n') {
                i + 2
            } else {
                i + 1
            }
        }
        '\\' if at(i + 1) == Some('\n') => i + 2,
        '#' if scan.tok.is_empty() => (i..s.len()).find(|&k| s[k] == '\n').unwrap_or(s.len()),
        '$' if at(i + 1) == Some('(') => {
            scan.commit();
            take_substitution(s, i + 2, scan.depth, scan.out)
        }
        '`' => {
            scan.commit();
            take_backtick(s, i + 1, scan.depth, scan.out)
        }
        '>' | '<' => redirection(scan, s, i),
        '&' if at(i + 1) == Some('>') => {
            scan.commit();
            let mut k = i + 2;
            if at(k) == Some('>') {
                k += 1;
            }
            scan.redir = 1;
            k
        }
        '&' => {
            scan.end_command();
            if at(i + 1) == Some('&') {
                i + 2
            } else {
                i + 1
            }
        }
        '|' | ';' | '(' | ')' => {
            scan.end_command();
            if c == '|' && matches!(at(i + 1), Some('|' | '&')) {
                i + 2
            } else {
                i + 1
            }
        }
        _ => {
            scan.tok.push(c);
            i + 1
        }
    }
}

/// Whether the command can name a write target at all, so the reader has to walk it: a plain
/// command of ordinary words can only name itself, as a lone word that is no writing verb.
fn needs_scan(cmd: &str) -> bool {
    if PATCH_HEADS.iter().any(|h| cmd.starts_with(h)) {
        return true;
    }
    if cmd.contains(['>', '<', '`', '\'', '"', '|', ';', '&', '(', ')', '{', '}'])
        || cmd.contains("$(")
    {
        return true;
    }
    let verbs: Vec<&str> = PATH_VERBS
        .iter()
        .chain(CONTENT_VERBS)
        .chain(SHELLS)
        .chain(INTERPRETERS)
        .copied()
        .chain(std::iter::once("sed"))
        .collect();
    let bytes = cmd.as_bytes();
    verbs.iter().any(|v| {
        cmd.match_indices(v).any(|(at, _)| {
            let before_ok = at == 0 || {
                let b = bytes[at - 1];
                !(b.is_ascii_alphanumeric() || b == b'_')
            };
            let after = bytes.get(at + v.len());
            before_ok && after.is_none_or(u8::is_ascii_whitespace)
        })
    })
}

/// The paths `cmd` acts on. A file tool passes a bare path, and that path is one it writes.
fn touched(cmd: &str) -> Touched {
    let mut out = Touched::default();
    if needs_scan(cmd) {
        write_targets_at(cmd, 0, &mut out);
    } else if !cmd.is_empty() && !cmd.chars().any(char::is_whitespace) {
        out.written.push(cmd.to_owned());
    }
    out
}

/// One path per entry that this command writes, deletes, moves or replaces.
#[must_use]
pub fn command_write_targets(cmd: &str) -> Vec<String> {
    touched(cmd).written
}

/// One path or pattern per entry that this command deletes with its folders, or moves away.
#[must_use]
pub fn command_taken(cmd: &str) -> Vec<String> {
    touched(cmd).taken
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(c: &str) -> Vec<String> {
        command_write_targets(c)
    }

    #[test]
    fn redirections_and_writing_verbs_name_their_targets() {
        assert_eq!(targets("echo hi > out.txt"), ["out.txt"]);
        assert_eq!(targets("cat a 2>> err.log"), ["err.log"]);
        assert_eq!(targets("rm -f a b"), ["a", "b"]);
        assert_eq!(targets("rm -r a"), ["a"]);
        assert_eq!(targets("rm -d a"), ["a"]);
        assert_eq!(targets("touch -r like -t 0102 a"), ["a"]);
        assert_eq!(targets("truncate -s 0 a"), ["a"]);
        assert_eq!(targets("cp -t dest src"), ["dest", "src"]);
        assert_eq!(targets("sed -i 's/a/b/' f.txt"), ["f.txt"]);
        assert_eq!(targets("sed -I '' 's/a/b/' f.txt"), ["f.txt"]);
        assert_eq!(targets("sed 's/a/b/' f.txt"), Vec::<String>::new());
        assert_eq!(targets("bash -c 'rm x'"), ["x"]);
        assert_eq!(targets("echo $(touch y)"), ["y", "echo"]);
        assert_eq!(targets("git commit -m 'deadline'"), Vec::<String>::new());
        assert_eq!(targets("notes.md"), ["notes.md"]);
        assert_eq!(targets("ls -la"), Vec::<String>::new());
    }

    #[test]
    fn what_a_command_takes_away_is_told_from_what_it_writes() {
        let none = Vec::<String>::new();
        assert_eq!(command_taken("rm -rf a 'b c'"), ["a", "b c"]);
        assert_eq!(command_taken("rm -f a"), none);
        assert_eq!(command_taken("rm --force a"), none);
        assert_eq!(command_taken("mv -v a b dest"), ["a", "b"]);
        assert_eq!(command_taken("mv -t dest a"), ["a"]);
        assert_eq!(command_taken("bash -c 'cd x && rm -r *'"), ["*"]);
        assert_eq!(command_taken("Remove-Item -Recurse -Force a"), ["a"]);
        assert_eq!(command_taken("Remove-Item -Force a"), none);
        assert_eq!(command_taken("cp -r a b"), none);
    }
}
