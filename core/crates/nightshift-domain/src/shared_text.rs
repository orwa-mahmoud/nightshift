//! How a record that others read names what belongs to one person's computer. A path inside the
//! project is written from the project's folder, any other path in the person's home folder opens
//! with `~`, and a conversation is named by a short label in place of its id. Every spelling a
//! record may hold is known here: a path in JSON, in a quoted command, in a `file:` link or
//! percent-encoded, a Windows path with either separator, and the folder name a tool makes of a
//! path.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;

/// The fewest characters of a conversation's id its label holds.
pub const LABEL: usize = 8;
/// The shortest id, other than a UUID, that is long enough to be found in a text by itself.
const LONG_ID: usize = 16;
/// Where a host's own way to open a conversation takes its id.
pub const ID: &str = "@ID@";
/// Where it takes the project's folder.
pub const WORKSPACE: &str = "@WORKSPACE@";

const UUID: &str = "[0-9A-Fa-f]{8}-(?:[0-9A-Fa-f]{4}-){3}[0-9A-Fa-f]{12}";
/// A separator of a path that starts at `/`, as JSON and a link write it too.
const SLASH: &str = r"\\?/|%2[Ff]";
/// A separator of a Windows path: `\` is doubled each time the text is quoted again.
const EITHER: &str = r"\\{1,4}|\\?/|%2[Ff]|%5[Cc]";
/// How a `file:` link opens, ahead of the path's own first separator.
const FILE_LINK: &str = r"(?:file(?::|%3[Aa])(?:(?:/|%2[Ff]){2}(?:localhost)?)?)?";
/// What stands where a text was cut to fit.
const CUT: char = '…';
/// What a list of ways to open one conversation puts between them.
pub const BETWEEN: &str = " · ";

static IDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(UUID).expect("compiles"));

/// The words that say the id after them is a conversation's.
static CONVERSATION_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?:^|[^a-z0-9])(?:session|conversation|transcript|worker|thread|resume|chat)s?(?:[ _-]?id)?(?:\\?["'`])?\s?[-:=/]?\s?(?:\\?["'`(])?$"#,
    )
    .expect("compiles")
});

/// Each conversation's label, by its id.
pub type Labels = BTreeMap<String, String>;

/// What a host's text about its own conversations looks like.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    /// The folder of the person's home the host keeps its transcripts under, such as `.claude`.
    pub folder: String,
    /// The commands and links that open one conversation, with [`ID`] and [`WORKSPACE`] in them.
    pub openers: Vec<String>,
}

/// How `ns` opens the conversation `label`, on the computer that ran it.
#[must_use]
pub fn opener(label: &str) -> String {
    format!("ns conversation {label}")
}

/// Whether `id` is long enough to be told from the words around it. A shorter one names nobody's
/// conversation by itself, and a record keeps it.
#[must_use]
pub fn stands_out(id: &str) -> bool {
    id.len() >= LONG_ID
}

/// Whether `label` can stand for `id`.
#[must_use]
pub fn labels(label: &str, id: &str) -> bool {
    label.len() >= LABEL && id.len() > label.len() && id.starts_with(label)
}

/// The label of `id`: its shortest beginning that no label in `taken` is, from [`LABEL`]
/// characters up; the whole id when it is no longer than that.
#[must_use]
pub fn label_for(id: &str, taken: &[&str]) -> String {
    (LABEL..id.len())
        .filter_map(|end| id.get(..end))
        .find(|l| !l.ends_with('-') && !taken.contains(l))
        .unwrap_or(id)
        .to_owned()
}

/// Whether `c` can stand inside a file's name without quotes.
fn in_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '+' | '@' | '~')
}

/// Whether the name a match ends goes on in `rest`: `/Users/dana` is no part of `/Users/danamark`.
fn goes_on(rest: &str) -> bool {
    let mut next = rest.chars();
    match next.next() {
        None => false,
        Some('.') => next.next().is_some_and(in_name),
        Some('%') => rest
            .get(1..3)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            .is_some_and(|b| !b.is_ascii() || in_name(char::from(b)) || b == b'.'),
        Some(c) => in_name(c),
    }
}

/// Whether what stands before a match is part of the same path, as in `/Volumes/Old/Users/dana`.
/// A one-letter flag takes its path with nothing between: `-I/opt/include`.
fn glued(before: &str) -> bool {
    let mut back = before.chars().rev();
    let Some(last) = back.next() else {
        return false;
    };
    if !in_name(last) && !matches!(last, '.' | '}' | ')') {
        return false;
    }
    let flag = last.is_ascii_alphabetic()
        && back.next() == Some('-')
        && back.next().is_none_or(char::is_whitespace);
    !flag
}

/// One character of a folder's name in every spelling a text gives it.
fn spelled(c: char) -> String {
    if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '~' | '.') {
        return regex::escape(&c.to_string());
    }
    let escape = crate::url_text::percent_encoded(&c.to_string());
    if c.is_ascii() {
        return format!(r"(?:\\?{}|(?i:{escape}))", regex::escape(&c.to_string()));
    }
    let mut json = String::new();
    for unit in c.encode_utf16(&mut [0; 2]) {
        put!(json, r"\\u{unit:04x}");
    }
    format!("(?:{c}|(?i:{escape}|{json}))")
}

/// One folder, found in a text however it is spelled there.
#[derive(Debug, Clone)]
struct Folder {
    path: String,
    spelled: Regex,
    /// Its name as a tool writes it in the name of a folder of its own: `-Users-dana`. Absent for a
    /// folder with one name, such as `/root`, which other paths hold as a plain word.
    slug: Option<Regex>,
}

/// Where a text names a folder.
struct Place<'t> {
    before: &'t str,
    /// The match up to and with the folder's first separator.
    lead: &'t str,
    separator: &'t str,
    after: &'t str,
}

/// The parts of `path`: its drive, whether `\` separates it, and its folders.
fn parts(path: &str) -> (Option<char>, bool, Vec<&str>) {
    let b = path.as_bytes();
    let drive =
        (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':').then(|| char::from(b[0]));
    let windows = drive.is_some() || path.starts_with(r"\\");
    let rest = if drive.is_some() { &path[2..] } else { path };
    let names = rest
        .split(|c: char| c == '/' || (windows && c == '\\'))
        .filter(|name| !name.is_empty())
        .collect();
    (drive, windows, names)
}

impl Folder {
    /// The folder at `path`; `None` for one that is not absolute, or is the root of its disk.
    fn at(path: &str) -> Option<Self> {
        let (drive, windows, names) = parts(path);
        if names.is_empty() || !crate::path_text::is_absolute(path) {
            return None;
        }
        let (separator, case) = if windows {
            (EITHER, "(?i)")
        } else {
            (SLASH, "")
        };
        let disk = drive.map_or_default(|d| {
            format!(r"(?:(?:\\\\\?\\|\\?/)?{d}(?::|%3A)|/(?:mnt/|cygdrive/)?{d})")
        });
        let spelled_names: Vec<String> = names
            .iter()
            .map(|name| name.chars().map(spelled).collect())
            .collect();
        let whole = spelled_names.join(&format!("(?:{separator})"));
        let compiled = |text: &str| Regex::new(text).expect("a folder's name compiles");
        let slug = (names.len() > 1).then(|| {
            let name: Vec<String> = names
                .iter()
                .map(|name| {
                    name.chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect()
                })
                .collect();
            compiled(&format!(
                "{case}(?P<separator>{separator})(?:[A-Za-z]-)?-?{}",
                name.join("-")
            ))
        });
        Some(Self {
            path: path.to_owned(),
            spelled: compiled(&format!(
                "{case}{FILE_LINK}{disk}(?P<separator>{separator}){whole}"
            )),
            slug,
        })
    }

    /// `text` with each place it names the folder written by `write`, which answers the text for
    /// it and how much of what follows that text takes in; `None` leaves the place as it is.
    fn written(&self, text: &str, write: &dyn Fn(&Place<'_>) -> Option<(String, usize)>) -> String {
        let mut out = String::with_capacity(text.len());
        let mut done = 0;
        for found in self.spelled.captures_iter(text) {
            let (Some(all), Some(separator)) = (found.get(0), found.name("separator")) else {
                continue;
            };
            let after = &text[all.end()..];
            if all.start() < done || goes_on(after) {
                continue;
            }
            let place = Place {
                before: &text[..all.start()],
                lead: &text[all.start()..separator.end()],
                separator: separator.as_str(),
                after,
            };
            if let Some((said, taken)) = write(&place) {
                out.push_str(&text[done..all.start()]);
                out.push_str(&said);
                done = all.end() + taken;
            }
        }
        out.push_str(&text[done..]);
        out
    }

    /// `text` with the folder, as the person's home, written `~`.
    fn as_home(&self, text: &str) -> String {
        let common = self.slug.is_none();
        let plain = self.written(text, &|place| {
            if !glued(place.before) {
                return Some(("~".to_owned(), 0));
            }
            (!common).then(|| (format!("{}~", place.lead), 0))
        });
        let Some(slug) = &self.slug else {
            return plain;
        };
        slug.replace_all(&plain, |found: &regex::Captures<'_>| {
            let end = found.get(0).map_or(0, |all| all.end());
            let goes_on = plain[end..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
            if goes_on {
                found[0].to_owned()
            } else {
                format!("{}~", &found["separator"])
            }
        })
        .into_owned()
    }

    /// `text` with `~` where it was cut in the middle of the folder's own name, as a command too
    /// long to show whole is: `cd /Users/da…`.
    fn cut_short(&self, text: &str) -> String {
        let above = self.path.rfind(['/', '\\']).map_or(0, |at| at + 1);
        let begun = |before: &str| {
            (above + 1..self.path.len())
                .rev()
                .filter_map(|end| self.path.get(..end))
                .find_map(|part| before.strip_suffix(part))
                .map(|before| format!("{before}~"))
        };
        let mut parts = text.split(CUT).peekable();
        let mut out = String::with_capacity(text.len());
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                out.push_str(part);
                break;
            }
            out.push_str(&begun(part).unwrap_or_else(|| part.to_owned()));
            out.push(CUT);
        }
        out
    }

    /// `text` with the folder, as the project's, left off every path inside it, and written `.`
    /// where a text names the folder alone. A path that only ends as the project's does stays.
    fn as_project(&self, text: &str) -> String {
        self.written(text, &|place| {
            if glued(place.before) {
                return None;
            }
            let inside = place.after.strip_prefix(place.separator).filter(|name| {
                name.starts_with(|c: char| {
                    c.is_alphanumeric()
                        || matches!(c, '.' | '_' | '*' | '$' | '{' | '%' | '@' | '+' | '(' | '[')
                })
            });
            Some(if inside.is_some() {
                (String::new(), place.separator.len())
            } else {
                (".".to_owned(), 0)
            })
        })
    }
}

/// One way a host opens a conversation, found in a text.
#[derive(Debug, Clone)]
struct Opener {
    host: String,
    /// What stands before the id.
    lead: String,
    whole: Regex,
}

/// Writes the text of records others read, for one project of one person.
#[derive(Debug, Clone)]
pub struct Writer {
    project: Vec<Folder>,
    home: Vec<Folder>,
    hosts: Vec<Host>,
    openers: Vec<Opener>,
}

/// The folders at `paths`, the longest name first: a folder's other name may hold it whole.
fn folders(paths: &[String]) -> Vec<Folder> {
    let mut paths: Vec<&String> = paths.iter().collect();
    paths.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    paths.dedup();
    paths.into_iter().filter_map(|p| Folder::at(p)).collect()
}

fn opener_of(host: &str, template: &str) -> Option<Opener> {
    let (lead, _) = template.split_once(ID)?;
    let whole = regex::escape(template)
        .replace('"', r#"\\?""#)
        .replace(ID, &format!("(?P<id>{UUID})"))
        .replace(WORKSPACE, r#"[^"\r\n]*?"#);
    Some(Opener {
        host: host.to_owned(),
        lead: lead.to_owned(),
        whole: Regex::new(&whole).expect("a host's opener compiles"),
    })
}

/// The part of `text` around `at` that has no white space or quote in it: before, and after.
fn word_around(text: &str, from: usize, to: usize) -> (&str, &str) {
    let ends = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>' | '|');
    let before = &text[..from];
    let after = &text[to..];
    let start = before
        .char_indices()
        .rev()
        .find(|(_, c)| ends(*c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    (
        &before[start..],
        &after[..after.find(ends).unwrap_or(after.len())],
    )
}

/// The last `keep` bytes of `text` or fewer, from the start of a character.
fn tail(text: &str, keep: usize) -> &str {
    let from = text.len().saturating_sub(keep);
    let from = (from..=text.len())
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(text.len());
    &text[from..]
}

impl Writer {
    /// The writer for the project at `project` and the home folder at `home`, each by every name
    /// it has, and for the registered `hosts`.
    #[must_use]
    pub fn new(project: &[String], home: &[String], hosts: Vec<Host>) -> Self {
        let openers = hosts
            .iter()
            .flat_map(|h| h.openers.iter().filter_map(move |t| opener_of(&h.name, t)))
            .collect();
        Self {
            project: folders(project),
            home: folders(home),
            hosts,
            openers,
        }
    }

    /// `text` with every path as a shared record writes it.
    #[must_use]
    pub fn paths(&self, text: &str) -> String {
        let inside = self
            .project
            .iter()
            .fold(text.to_owned(), |text, f| f.as_project(&text));
        self.home
            .iter()
            .fold(inside, |text, f| f.cut_short(&f.as_home(&text)))
    }

    /// The host whose conversation the id between `before` and `after` is: empty when the text
    /// does not say whose, `None` when nothing says it is a conversation's.
    fn host_of(&self, before: &str, (word, rest): (&str, &str)) -> Option<&str> {
        if let Some(o) = self.openers.iter().find(|o| before.ends_with(&o.lead)) {
            return Some(&o.host);
        }
        let named = self.hosts.iter().find(|h| {
            before
                .strip_suffix(':')
                .and_then(|b| b.strip_suffix(h.name.as_str()))
                .is_some_and(|b| !b.ends_with(|c: char| c.is_alphanumeric()))
                || (!h.folder.is_empty() && word.contains(&format!("/{}/", h.folder)))
        });
        if let Some(h) = named {
            return Some(&h.name);
        }
        let kept = word.contains("/~-") || rest.contains(".jsonl");
        (kept || CONVERSATION_WORDS.is_match(tail(before, 40))).then_some("")
    }

    /// The ids of the conversations `text` names, whose paths are written already, each with its
    /// host, or with an empty one where the text does not say: those in `known`, those `held` has
    /// a transcript of, and every id that stands where a conversation's does. Any other id stays
    /// what it is.
    #[must_use]
    pub fn conversations(
        &self,
        text: &str,
        known: &Labels,
        held: &dyn Fn(&str) -> bool,
    ) -> BTreeMap<String, String> {
        let mut found: BTreeMap<String, String> = BTreeMap::new();
        for id in IDS.find_iter(text) {
            let around = word_around(text, id.start(), id.end());
            let host = self.host_of(&text[..id.start()], around);
            let id = id.as_str();
            if host.is_none() && !known.contains_key(id) && !held(id) {
                continue;
            }
            let entry = found.entry(id.to_owned()).or_default();
            if entry.is_empty() {
                host.unwrap_or_default().clone_into(entry);
            }
        }
        for id in known.keys().filter(|id| found_alone(text, id)) {
            found.entry(id.clone()).or_default();
        }
        found
    }

    /// `text` with each conversation in `labels` named by its label, and each host's own way to
    /// open one replaced by the command that opens it from its label.
    #[must_use]
    pub fn named(&self, text: &str, labels: &Labels) -> String {
        if labels.is_empty() {
            return text.to_owned();
        }
        let mut out = text.to_owned();
        for o in &self.openers {
            let next = o.whole.replace_all(&out, |found: &regex::Captures<'_>| {
                let end = found.get(0).map_or(0, |all| all.end());
                let more = out[end..].starts_with(" -");
                match labels.get(&found["id"]).filter(|_| !more) {
                    Some(label) => opener(label),
                    None => found[0].to_owned(),
                }
            });
            out = next.into_owned();
        }
        for label in labels.values() {
            let once = opener(label);
            let twice = format!("{once}{BETWEEN}{once}");
            while out.contains(&twice) {
                out = out.replace(&twice, &once);
            }
        }
        let mut out = IDS
            .replace_all(&out, |found: &regex::Captures<'_>| {
                labels
                    .get(&found[0])
                    .cloned()
                    .unwrap_or_else(|| found[0].to_owned())
            })
            .into_owned();
        for (id, label) in labels {
            if found_alone(&out, id) {
                out = out.replace(id.as_str(), label);
            }
        }
        out
    }
}

/// Whether `text` holds `id`, one that is no UUID and too long to stand there by chance.
fn found_alone(text: &str, id: &str) -> bool {
    stands_out(id) && !IDS.is_match(id) && text.contains(id)
}

#[cfg(test)]
mod tests {
    use super::{label_for, Host, Labels, Writer};

    const ONE: &str = "5c0e8a1f-6a2b-4c3d-9e4f-0a1b2c3d4e5f";
    const TURN: &str = "91d2b3c4-0000-4000-8000-00000000aaaa";

    fn hosts() -> Vec<Host> {
        vec![
            Host {
                name: "claude".to_owned(),
                folder: ".claude".to_owned(),
                openers: vec![
                    "claude --resume @ID@".to_owned(),
                    "editor://open?session=@ID@".to_owned(),
                ],
            },
            Host {
                name: "cursor".to_owned(),
                folder: ".cursor".to_owned(),
                openers: vec![r#"agent --resume="@ID@" --workspace "@WORKSPACE@""#.to_owned()],
            },
        ]
    }

    fn writer(project: &str, home: &str) -> Writer {
        Writer::new(&[project.to_owned()], &[home.to_owned()], hosts())
    }

    fn mac() -> Writer {
        writer("/Users/dana/work/harbor", "/Users/dana")
    }

    /// `text` as a shared record writes it when no conversation was seen before.
    fn shared(w: &Writer, text: &str) -> String {
        let placed = w.paths(text);
        let labels: Labels = w
            .conversations(&placed, &Labels::new(), &|_| false)
            .into_keys()
            .map(|id| (id.clone(), label_for(&id, &[])))
            .collect();
        w.named(&placed, &labels)
    }

    #[test]
    fn a_path_in_the_project_opens_at_its_folder_and_one_at_home_with_a_tilde() {
        let w = mac();
        for (text, want) in [
            (
                "git -C \"/Users/dana/work/harbor/api\" merge --ff-only work/a",
                "git -C \"api\" merge --ff-only work/a",
            ),
            ("cd /Users/dana/work/harbor && npm test", "cd . && npm test"),
            ("Files in /Users/dana/work/harbor/", "Files in ./"),
            ("Read /Users/dana/notes.md.", "Read ~/notes.md."),
            ("home is /Users/dana.", "home is ~."),
            ("--out=/Users/dana/x -I/Users/dana/inc", "--out=~/x -I~/inc"),
            ("/Users/dana/work/harbor-old/a", "~/work/harbor-old/a"),
            (
                "/Users/danamark/a /Users/dana.old/b",
                "/Users/danamark/a /Users/dana.old/b",
            ),
            ("/Volumes/Backup/Users/dana/a", "/Volumes/Backup/~/a"),
            ("/opt/tools/bin", "/opt/tools/bin"),
            ("cat a && cd /Users/da…", "cat a && cd ~…"),
            ("ls /Users/…; cd /Users/dana/no…", "ls /Users/…; cd ~/no…"),
        ] {
            assert_eq!(w.paths(text), want, "{text}");
        }
    }

    #[test]
    fn a_path_is_found_in_json_in_a_link_and_percent_encoded() {
        let w = mac();
        for (text, want) in [
            (
                r#"{"cwd":"\/Users\/dana\/work\/harbor\/api","log":"/Users/dana/a\n"}"#,
                r#"{"cwd":"api","log":"~/a\n"}"#,
            ),
            (
                "[log](file:///Users/dana/work/harbor/run%201.log)",
                "[log](run%201.log)",
            ),
            ("open?path=%2FUsers%2Fdana%2Fnotes", "open?path=~%2Fnotes"),
            (
                "~/.claude/projects/-Users-dana-work-harbor/a.jsonl",
                "~/.claude/projects/~-work-harbor/a.jsonl",
            ),
        ] {
            assert_eq!(w.paths(text), want, "{text}");
        }
        let named = writer("/srv/none", "/Users/josé díaz");
        assert_eq!(
            named.paths(
                r"/Users/josé\ díaz/a /Users/jos%C3%A9%20d%C3%ADaz/b /Users/jos\u00e9 d\u00EDaz/c"
            ),
            "~/a ~/b ~/c"
        );
    }

    #[test]
    fn a_windows_path_is_found_with_either_separator_and_drive_spelling() {
        let w = writer(r"C:\Users\Dana\harbor", r"C:\Users\Dana");
        for (text, want) in [
            (r"cd C:\Users\Dana\harbor\api", r"cd api"),
            (
                r#"{"cwd":"C:\\Users\\Dana\\harbor\\api"}"#,
                r#"{"cwd":"api"}"#,
            ),
            ("c:/users/dana/notes.md", "~/notes.md"),
            (
                "/c/Users/Dana/notes.md /mnt/c/Users/Dana/b",
                "~/notes.md ~/b",
            ),
            ("file:///C:/Users/Dana/a%20b", "~/a%20b"),
            (r"\\?\C:\Users\Dana\a", r"~\a"),
            (r"D:\Users\Dana2\a", r"D:\Users\Dana2\a"),
        ] {
            assert_eq!(w.paths(text), want, "{text}");
        }
    }

    #[test]
    fn a_home_with_one_common_name_is_no_part_of_other_paths() {
        let w = writer("/srv/harbor", "/root");
        assert_eq!(
            w.paths("/root/.cache src/root/index.ts /rooted"),
            "~/.cache src/root/index.ts /rooted"
        );
    }

    #[test]
    fn a_conversation_is_named_by_its_label_and_every_other_id_stays() {
        let w = mac();
        assert_eq!(
            shared(
                &w,
                &format!("<!-- shared cursor:{ONE}:{TURN} 1 2 3 4 5 -->")
            ),
            format!("<!-- shared cursor:5c0e8a1f:{TURN} 1 2 3 4 5 -->")
        );
        for text in [
            format!(r#"{{"session_id":"{ONE}"}}"#),
            format!("resuming CLI worker {ONE}"),
            format!("/tmp/tool/-Users-dana-work/{ONE}/scratch"),
            format!("/Users/dana/.claude/projects/x/{ONE}/agent"),
        ] {
            assert!(!shared(&w, &text).contains(ONE), "{text}");
        }
        let order = format!("the order {ONE} was refunded");
        assert_eq!(shared(&w, &order), order);
    }

    #[test]
    fn a_hosts_own_way_to_open_a_conversation_becomes_the_command_that_takes_its_label() {
        let w = mac();
        assert_eq!(
            shared(
                &w,
                &format!("One thread: claude --resume {ONE} · editor://open?session={ONE}")
            ),
            "One thread: ns conversation 5c0e8a1f"
        );
        assert_eq!(
            shared(
                &w,
                &format!(
                    "Resume with: agent --resume=\"{ONE}\" --workspace \"/Users/dana/work/harbor\""
                )
            ),
            "Resume with: ns conversation 5c0e8a1f"
        );
        assert_eq!(
            shared(&w, &format!("claude --resume {ONE} -p go")),
            "claude --resume 5c0e8a1f -p go"
        );
    }

    #[test]
    fn a_shared_text_written_again_stays_as_it_is() {
        let w = mac();
        let once = shared(
            &w,
            &format!("cd /Users/dana/work/harbor/api && claude --resume {ONE} # /Users/dana/x"),
        );
        assert_eq!(shared(&w, &once), once);
    }

    #[test]
    fn two_conversations_that_open_alike_get_labels_of_their_own() {
        assert_eq!(label_for(ONE, &[]), "5c0e8a1f");
        assert_eq!(label_for(ONE, &["5c0e8a1f"]), "5c0e8a1f-6");
        assert_eq!(label_for("short", &[]), "short");
    }
}
