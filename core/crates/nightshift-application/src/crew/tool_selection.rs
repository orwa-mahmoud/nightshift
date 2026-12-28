//! Which tools a host's worker can be started with, from the host's descriptor: whether its CLI
//! takes a list of them, the tools its worker cannot run without, which of those a list leaves
//! out, and the arguments that start or resume a worker with the tools the rules choose, those it
//! cannot run without added at a launch, which the shift log says once. It also reads what the
//! rules' tool selection holds that a launch cannot follow, and which lists a change of the rules
//! would leave short, for the places the owner writes them. Shared code names no host and no tool.

use nightshift_domain::rules::{Kind, AGENTS_BLOCK};
use serde_json::{Map, Value};

use crate::host::hosts;
use crate::project::site::Site;
use crate::record::decisions::ParkNotice;
use crate::rules::rules_loader::{self, Rules, Strictness};
use crate::shift::shift_log;

/// The names a descriptor field lists, separated by blanks.
fn words(host: &str, field: &str) -> Vec<String> {
    hosts::field(host, field)
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// Whether `host`'s CLI takes a list of the tools a worker starts with: its descriptor spells the
/// flag that carries the list, or names the tool families the CLI switches off.
#[must_use]
pub fn selects(host: &str) -> bool {
    let set = |name: &str| hosts::field(host, name).is_some_and(|v| !v.trim().is_empty());
    set("TOOLS_FLAG") || set("TOOL_FAMILIES")
}

/// The tools a worker on `host` cannot run without.
#[must_use]
pub fn needed(host: &str) -> Vec<String> {
    words(host, "TOOLS_NEEDED")
}

/// The tool families `host`'s CLI switches off, the only names a list for it can hold; none on a
/// host whose list names tools.
#[must_use]
pub fn families(host: &str) -> Vec<String> {
    words(host, "TOOL_FAMILIES")
}

/// The hosts whose CLI takes a list of the tools a worker starts with.
#[must_use]
pub fn selecting_hosts() -> Vec<String> {
    hosts::names()
        .into_iter()
        .filter(|host| selects(host))
        .map(str::to_owned)
        .collect()
}

/// Whether a list on `host` can hold `name`: on a host that names tool families, only one of
/// them; on another host that takes a list, any name; on a host that takes none, no name.
fn takes(host: &str, name: &str) -> bool {
    let named = families(host);
    if named.is_empty() {
        selects(host)
    } else {
        named.iter().any(|f| f == name)
    }
}

/// The tools a worker on `host` cannot run without that `tools` leaves out. Only a name the list
/// can hold counts: a needed tool no list can name, such as a shell the CLI never switches off, is
/// never missing.
#[must_use]
pub fn missing(host: &str, tools: &[String]) -> Vec<String> {
    needed(host)
        .into_iter()
        .filter(|tool| takes(host, tool) && !tools.contains(tool))
        .collect()
}

/// The key in rules.json of `host`'s entry under `agents.toolSelection`.
fn entry_key(host: &str) -> String {
    format!("{AGENTS_BLOCK}.toolSelection.{host}")
}

/// The key in rules.json of the list a worker on `host` starts with.
fn list_key(host: &str) -> String {
    format!("{}.tools", entry_key(host))
}

/// A list that leaves out tools a worker on its host cannot run without.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortfall {
    pub host: String,
    /// The tools it leaves out, in the order the host's descriptor names them.
    pub missing: Vec<String>,
}

impl Shortfall {
    /// The key in rules.json of the host's entry, which states the list or turns it on.
    #[must_use]
    pub fn entry(&self) -> String {
        entry_key(&self.host)
    }

    /// The key in rules.json of the list.
    #[must_use]
    pub fn key(&self) -> String {
        list_key(&self.host)
    }
}

/// What one host's entry under `agents.toolSelection` holds that its workers' launches cannot
/// follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Flaw {
    /// The entry's key names no host whose CLI takes a list of tools: a misspelt `claud`, or a
    /// host that cannot select them.
    NotSelecting { host: String },
    /// The list names something that is not one of the tool families the host's CLI switches off.
    UnknownFamily { host: String, name: String },
    /// The list of a selection that is on leaves out tools a worker cannot run without.
    Short(Shortfall),
}

impl Flaw {
    /// The key in rules.json it is found at: the host's entry, or its list.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::NotSelecting { host } => entry_key(host),
            Self::UnknownFamily { host, .. } => list_key(host),
            Self::Short(short) => short.key(),
        }
    }
}

/// The hosts `rules` keep an entry for under `agents.toolSelection`, in the order they are read.
fn entries(rules: &Rules) -> Vec<String> {
    rules
        .rows
        .iter()
        .filter(|r| r.p1 == AGENTS_BLOCK && r.p3.is_empty() && r.kind == Kind::Object)
        .filter_map(|r| r.p2.strip_prefix("toolSelection."))
        .filter(|host| !host.contains('.'))
        .map(str::to_owned)
        .collect()
}

/// Whether `before` and `after`, what one rules file holds, state the same under
/// `agents.toolSelection`: then a change from the one to the other shortens no worker's list.
#[must_use]
pub fn stated_alike(before: &Map<String, Value>, after: &Map<String, Value>) -> bool {
    fn stated(doc: &Map<String, Value>) -> Option<&Value> {
        doc.get(AGENTS_BLOCK)?.get("toolSelection")
    }
    stated(before) == stated(after)
}

/// The list `rules` state for `host`, as the narrowest file that states one holds it, written as
/// compact JSON; `None` when none does.
fn stated_list(rules: &Rules, host: &str) -> Option<String> {
    rules.get_in(AGENTS_BLOCK, &format!("toolSelection.{host}.tools"))
}

/// The names on the list `rules` state for `host`; none when no list is stated.
fn list_of(rules: &Rules, host: &str) -> Vec<String> {
    stated_list(rules, host)
        .and_then(|list| serde_json::from_str(&list).ok())
        .unwrap_or_default()
}

/// What `tools`, a list for `host`, leaves out that a worker there cannot run without.
fn shortfall(host: &str, tools: &[String]) -> Option<Shortfall> {
    let left_out = missing(host, tools);
    (!left_out.is_empty()).then(|| Shortfall {
        host: host.to_owned(),
        missing: left_out,
    })
}

/// What each host's entry under `agents.toolSelection` in `rules` holds that its workers'
/// launches cannot follow: a key that names no host whose CLI takes a list, on a host that names
/// tool families each name its list holds that is none of them, and, while its selection is on,
/// the tools its list leaves out that a worker cannot run without.
#[must_use]
pub fn flaws(rules: &Rules) -> Vec<Flaw> {
    let mut found = Vec::new();
    for host in entries(rules) {
        if !selects(&host) {
            found.push(Flaw::NotSelecting { host });
            continue;
        }
        let tools = list_of(rules, &host);
        for name in tools.iter().filter(|name| !takes(&host, name)) {
            found.push(Flaw::UnknownFamily {
                host: host.clone(),
                name: name.clone(),
            });
        }
        if chosen(rules, &host).is_some() {
            found.extend(shortfall(&host, &tools).map(Flaw::Short));
        }
    }
    found
}

/// Whether a change of the rules in force from `before` to `after` decides the list `host`'s
/// worker would start with: it sets the list in the file it writes, which then holds `own`, whether
/// the selection is on or not, or the selection is on after it and it turned the selection on or
/// took the file's own list off. With the selection off, a list taken off only gives way to the one
/// a broader file states.
fn decides_list(before: &Rules, after: &Rules, own: &Rules, host: &str) -> bool {
    let changed = stated_list(before, host) != stated_list(after, host);
    let set = changed && stated_list(own, host).is_some();
    let on = chosen(after, host).is_some();
    set || (on && (changed || chosen(before, host).is_none()))
}

/// The lists that a change of the rules in force from `before` to `after` leaves without a tool
/// a worker on their host cannot run without, of each list the change decides; `own` is what the
/// file it writes then holds. A list it leaves as it was is not counted, so a change of another
/// rule is never held up by one.
#[must_use]
pub fn shortened(before: &Rules, after: &Rules, own: &Rules) -> Vec<Shortfall> {
    entries(after)
        .into_iter()
        .filter(|host| decides_list(before, after, own, host))
        .filter_map(|host| shortfall(&host, &list_of(after, &host)))
        .collect()
}

/// The tools `rules` start a worker on `host` with: its selection's list when the selection is
/// on, and none when the selection names none; `None` when it is off or nobody states it.
#[must_use]
pub fn chosen(rules: &Rules, host: &str) -> Option<Vec<String>> {
    let on = rules.get_in(AGENTS_BLOCK, &format!("toolSelection.{host}.enabled"));
    (on.as_deref() == Some("true")).then(|| list_of(rules, host))
}

/// Whether `program`, a command's first word, starts `host`'s own CLI: its file name is the name
/// the host's descriptor gives the CLI, or another name the descriptor lists for it.
fn starts_cli(host: &str, program: &str) -> bool {
    let name = program.rsplit(['/', '\\']).next().unwrap_or("");
    [words(host, "BIN"), words(host, "BIN_ALIASES")]
        .concat()
        .iter()
        .any(|cli| cli == name)
}

/// The arguments that start a worker on `host` with the tools the rules of `site` choose, read
/// again at every launch, for a command whose first word is `program` and whose words after it,
/// then any after `--`, are `owner_args`: [`flags_on_resume`]'s when those words resume a recorded
/// conversation, as [`resumes`] reads them, else [`flags`]'s; none when `program` does not start
/// the host's own CLI or its selection is not on. Each tool the worker cannot run without that the
/// list leaves out is added after it, and when that changes what the worker is handed, the shift
/// log says so once.
#[must_use]
pub fn launch_flags(site: &Site, host: &str, program: &str, owner_args: &[String]) -> Vec<String> {
    if !starts_cli(host, program) {
        return Vec::new();
    }
    let Some(tools) = rules_loader::load(site, Strictness::Lenient, &ParkNotice)
        .ok()
        .and_then(|rules| chosen(&rules, host))
    else {
        return Vec::new();
    };
    let resumed = resumes(host, owner_args);
    let flags = |tools: &[String]| {
        if resumed {
            flags_on_resume(host, tools, owner_args)
        } else {
            flags(host, tools, owner_args)
        }
    };
    let added = missing(host, &tools);
    let handed = flags(&[tools.as_slice(), &added].concat());
    if handed != flags(&tools) {
        shift_log::note_once(site, &added_line(host, &added));
    }
    handed
}

/// The shift-log line that says `added` went on the list of a worker on `host`.
fn added_line(host: &str, added: &[String]) -> String {
    let them = if added.len() == 1 { "it" } else { "them" };
    format!(
        "tools added for a worker on the {host} host: {}, which it cannot run without; rules.json still leaves {them} out",
        added.join(", ")
    )
}

/// One option an argument list sets: the option, and the value it is given, if any.
type Setting = (String, Option<String>);

/// The short option that `option` spells on `host`, when its descriptor pairs `option` with one as
/// `<long>=<short>`; else `option` itself.
fn short_form(host: &str, option: &str) -> String {
    words(host, "OPTION_ALIASES")
        .iter()
        .find_map(|pair| {
            let (long, short) = pair.split_once('=')?;
            (long == option).then(|| short.to_owned())
        })
        .unwrap_or_else(|| option.to_owned())
}

/// The option a word names and the value written in that same word: after the first `=` of a
/// long option, or straight after a short option's one letter, past an `=` if one comes first.
/// `None` for an option written alone.
fn attached(word: &str) -> Option<(&str, &str)> {
    if word.starts_with("--") {
        return word.split_once('=');
    }
    let (at, _) = word.char_indices().nth(2)?;
    let (option, value) = word.split_at(at);
    Some((option, value.strip_prefix('=').unwrap_or(value)))
}

/// The options `arguments` set on `host`, read by position as its CLI reads them, up to a `--`:
/// each option with its value, written in the same word or as the next word when that word is no
/// option, and each long option the descriptor pairs with a short one read as the short one. A
/// word that is neither an option nor an option's value sets nothing.
fn settings(host: &str, arguments: &[String]) -> Vec<Setting> {
    let mut set = Vec::new();
    let mut words = arguments.iter().peekable();
    while let Some(word) = words.next() {
        if word == "--" {
            break;
        }
        if !word.starts_with('-') {
            continue;
        }
        let (option, value) = match attached(word) {
            Some((option, value)) => (option, Some(value.to_owned())),
            None => (
                word.as_str(),
                words.next_if(|next| !next.starts_with('-')).cloned(),
            ),
        };
        set.push((short_form(host, option), value));
    }
    set
}

/// The key a setting sets when its value is a key and what it is set to: the option, and the
/// value up to its first `=`.
fn key((option, value): &Setting) -> Option<(&str, &str)> {
    let (key, _) = value.as_deref()?.split_once('=')?;
    Some((option, key))
}

/// An owner's setting as its CLI reads it: where the value sets a key, the blanks around the key
/// and around what it is set to taken out.
fn trimmed((option, value): Setting) -> Setting {
    let value = value.map(|value| match value.split_once('=') {
        Some((key, to)) => format!("{}={}", key.trim(), to.trim()),
        None => value,
    });
    (option, value)
}

/// The arguments that start a worker on `host` with `tools`: on a host that takes a list, the
/// list joined with commas after its flag, as one argument; on a host that names tool families,
/// the words that turn off each family the list leaves out, in the descriptor's order. The
/// owner's own arguments, read by position and with the blanks around a key and its value taken
/// out, win where they turn something on: none is added when they set the list's option, and a
/// family's words are left out when they set an option the descriptor says turns that family on.
/// Where a family's word sets a key, the owner's own setting of that key with the same option, in
/// its short or long form, decides it, and the word is left out. Any other argument of the owner's
/// that turns a family off leaves the family's words in.
#[must_use]
pub fn flags(host: &str, tools: &[String], owner_args: &[String]) -> Vec<String> {
    switches(host, tools, owner_args, |family| {
        words(host, &format!("TOOL_OFF_{family}"))
    })
}

/// As [`flags`], for a launch that resumes a recorded conversation: a family whose descriptor gives
/// other arguments on resume is turned off with those.
#[must_use]
pub fn flags_on_resume(host: &str, tools: &[String], owner_args: &[String]) -> Vec<String> {
    switches(host, tools, owner_args, |family| {
        let on_resume = words(host, &format!("TOOL_OFF_ON_RESUME_{family}"));
        if on_resume.is_empty() {
            words(host, &format!("TOOL_OFF_{family}"))
        } else {
            on_resume
        }
    })
}

/// Whether `arguments`, the words after a CLI's name, resume a recorded conversation on `host`, so
/// that its families are turned off with their resume arguments: before any `--`, they hold the
/// words of the subcommand its descriptor names for that, in its order, with any other words before
/// or between them, so an option whose value is one of those words counts too. A host that names
/// none is never resumed this way.
#[must_use]
pub fn resumes(host: &str, arguments: &[String]) -> bool {
    let subcommand = words(host, "RESUME_SUBCOMMAND");
    let mut before_dashes = arguments.iter().take_while(|word| *word != "--");
    !subcommand.is_empty()
        && subcommand
            .iter()
            .all(|word| before_dashes.any(|owners| owners == word))
}

/// What [`flags`] gives, with `off` the words that turn a family off on this launch.
fn switches(
    host: &str,
    tools: &[String],
    owner_args: &[String],
    off: impl Fn(&str) -> Vec<String>,
) -> Vec<String> {
    let owners: Vec<Setting> = settings(host, owner_args)
        .into_iter()
        .map(trimmed)
        .collect();
    let flag = hosts::field(host, "TOOLS_FLAG").unwrap_or_default();
    if !flag.trim().is_empty() {
        let option = flag.split('=').next().unwrap_or_default();
        if owners.iter().any(|(given, _)| given == option) {
            return Vec::new();
        }
        return vec![format!("{flag}{}", tools.join(","))];
    }
    let turned_on = |family: &str| {
        let on = settings(host, &words(host, &format!("TOOL_ON_{family}")));
        on.iter().any(|setting| owners.contains(setting))
    };
    let owners_keys: Vec<(&str, &str)> = owners.iter().filter_map(key).collect();
    words(host, "TOOL_FAMILIES")
        .into_iter()
        .filter(|family| !tools.contains(family) && !turned_on(family))
        .flat_map(|family| settings(host, &off(&family)))
        .filter(|setting| !key(setting).is_some_and(|k| owners_keys.contains(&k)))
        .flat_map(|(option, value)| std::iter::once(option).chain(value))
        .collect()
}

#[cfg(test)]
mod tests {
    use nightshift_domain::rules::scan;

    use super::*;

    /// The words that turn all ten of Codex's tool families off on `codex exec`, in its
    /// descriptor's order.
    const EVERY_FAMILY_OFF: [&str; 23] = [
        "-c",
        "web_search=\"disabled\"",
        "--disable",
        "view_image",
        "--no-subagents",
        "--disable",
        "multi_agent_v2",
        "--disable",
        "multi_agent",
        "-c",
        "tools.update_plan.enabled=false",
        "-c",
        "tools.experimental_request_user_input.enabled=false",
        "--disable",
        "apps",
        "--disable",
        "image_generation",
        "--disable",
        "goals",
        "--disable",
        "sleep_tool",
        "--disable",
        "tool_suggest",
    ];

    /// The words that turn the subagents family off on `codex exec`.
    const SUBAGENTS_OFF: [&str; 5] = [
        "--no-subagents",
        "--disable",
        "multi_agent_v2",
        "--disable",
        "multi_agent",
    ];

    fn listed(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    /// `words` with `kept`, the words of one family left on, taken out.
    fn without(mut words: Vec<String>, kept: &[&str]) -> Vec<String> {
        let at = words
            .windows(kept.len())
            .position(|w| w == kept)
            .expect("the family's words are among them");
        words.drain(at..at + kept.len());
        words
    }

    /// Every family's words but `kept`'s, the words of the one family left on.
    fn all_off_but(kept: &[&str]) -> Vec<String> {
        without(listed(&EVERY_FAMILY_OFF), kept)
    }

    /// The rules one file holding `text` gives.
    fn rules(text: &str) -> Rules {
        Rules {
            rows: scan(text).expect("the rules read"),
        }
    }

    #[test]
    fn a_claude_list_goes_after_its_flag_as_one_argument() {
        let tools = listed(&["Bash", "PowerShell", "Skill", "Read"]);
        assert_eq!(
            flags("claude", &tools, &[]),
            ["--tools=Bash,PowerShell,Skill,Read"]
        );
    }

    #[test]
    fn an_empty_codex_list_turns_all_ten_families_off_in_order() {
        assert_eq!(flags("codex", &[], &[]), EVERY_FAMILY_OFF);
    }

    #[test]
    fn a_codex_family_on_the_list_is_left_on() {
        assert_eq!(
            flags("codex", &listed(&["view_image"]), &[]),
            all_off_but(&["--disable", "view_image"])
        );
        let every = words("codex", "TOOL_FAMILIES");
        assert_eq!(every.len(), 10, "{every:?}");
        assert_eq!(flags("codex", &every, &[]), [] as [String; 0]);
    }

    /// What a Codex worker under an empty list is handed beside the owner's own `words`.
    fn codex_beside(words: &[&str]) -> Vec<String> {
        flags("codex", &[], &listed(words))
    }

    /// The owner's arguments among `cases` whose Codex worker is not handed the words beside them.
    fn read_wrongly(cases: &[(Vec<&str>, Vec<String>)]) -> Vec<String> {
        cases
            .iter()
            .filter(|(owner, handed)| codex_beside(owner) != *handed)
            .map(|(owner, _)| format!("{owner:?}"))
            .collect()
    }

    #[test]
    fn an_owners_own_tools_option_wins_whole() {
        let tools = listed(&["Bash", "PowerShell", "Skill"]);
        let claude = |owner: &[&str]| flags("claude", &tools, &listed(owner));
        let rules_list = ["--tools=Bash,PowerShell,Skill"];
        assert_eq!(claude(&["--tools=Read"]), [] as [String; 0]);
        assert_eq!(claude(&["--tools", "Read"]), [] as [String; 0]);
        assert_eq!(claude(&["--model", "opus"]), rules_list);
        assert_eq!(claude(&["--add-dir", "tools"]), rules_list);
        assert_eq!(claude(&["--", "--tools=Read"]), rules_list);
    }

    #[test]
    fn an_owners_word_that_turns_a_feature_on_keeps_its_familys_off_words_out() {
        let features = [
            "view_image",
            "apps",
            "image_generation",
            "goals",
            "sleep_tool",
            "tool_suggest",
        ];
        for feature in features {
            let joined = format!("--enable={feature}");
            let config = format!("features.{feature}=true");
            for owner in [
                vec!["--enable", feature],
                vec![joined.as_str()],
                vec!["-c", config.as_str()],
            ] {
                let kept = all_off_but(&["--disable", feature]);
                assert_eq!(codex_beside(&owner), kept, "{owner:?}");
            }
        }
    }

    #[test]
    fn an_owners_word_that_turns_subagents_on_keeps_its_off_words_out() {
        for owner in [
            vec!["--subagents"],
            vec!["--enable", "multi_agent_v2"],
            vec!["--enable=multi_agent"],
            vec!["-c", "features.multi_agent_v2=true"],
            vec!["-c", "features.multi_agent=true"],
            vec!["-c", "agents.enabled=true"],
        ] {
            let kept = all_off_but(&SUBAGENTS_OFF);
            assert_eq!(codex_beside(&owner), kept, "{owner:?}");
        }
    }

    #[test]
    fn a_bare_flag_takes_no_value_from_the_word_after_it() {
        assert_eq!(
            codex_beside(&["--subagents", "--enable", "apps"]),
            without(all_off_but(&SUBAGENTS_OFF), &["--disable", "apps"])
        );
    }

    #[test]
    fn an_owners_long_or_attached_spelling_of_an_option_reads_as_the_option() {
        let web_search = ["-c", "web_search=\"disabled\""];
        for (owner, kept) in [
            (
                vec!["--config", "features.view_image=true"],
                ["--disable", "view_image"],
            ),
            (vec!["--config=features.apps=true"], ["--disable", "apps"]),
            (vec!["-cfeatures.goals=true"], ["--disable", "goals"]),
            (
                vec!["-c=features.image_generation=true"],
                ["--disable", "image_generation"],
            ),
            (vec!["--config", "web_search=\"live\""], web_search),
        ] {
            assert_eq!(codex_beside(&owner), all_off_but(&kept), "{owner:?}");
        }
    }

    #[test]
    fn a_flag_codex_exec_refuses_turns_nothing_on() {
        assert_eq!(codex_beside(&["--search"]), EVERY_FAMILY_OFF);
    }

    #[test]
    fn an_owners_word_that_turns_a_family_off_leaves_nightshifts_own() {
        for owner in [
            vec!["--no-subagents"],
            vec!["--disable", "multi_agent"],
            vec!["--disable=apps"],
        ] {
            assert_eq!(codex_beside(&owner), EVERY_FAMILY_OFF, "{owner:?}");
        }
    }

    #[test]
    fn an_owners_own_setting_of_a_key_decides_that_key() {
        let web_search = ["-c", "web_search=\"disabled\""];
        let update_plan = ["-c", "tools.update_plan.enabled=false"];
        let request_user_input = ["-c", "tools.experimental_request_user_input.enabled=false"];
        for (owner, decided) in [
            (vec!["-c", "web_search=\"live\""], web_search),
            (vec!["-c", "web_search=live"], web_search),
            (vec!["-c", "web_search=\"disabled\""], web_search),
            (vec!["-c", "tools.update_plan.enabled=true"], update_plan),
            (request_user_input.to_vec(), request_user_input),
        ] {
            assert_eq!(codex_beside(&owner), all_off_but(&decided), "{owner:?}");
        }
    }

    #[test]
    fn an_owners_setting_with_blanks_around_its_key_or_value_keeps_its_family_on() {
        let apps = all_off_but(&["--disable", "apps"]);
        let cases = [
            (vec!["-c", "features.apps = true"], apps.clone()),
            (vec!["-c", "features.apps= true"], apps.clone()),
            (vec!["-c", " features.apps=true"], apps.clone()),
            (vec!["-c", "features.apps=true "], apps.clone()),
            (vec!["-c", "features.apps\t=\ttrue"], apps.clone()),
            (vec!["-c", "features.apps\u{a0}=\u{a0}true"], apps.clone()),
            (vec!["--config", "features.apps = true"], apps.clone()),
            (vec!["-cfeatures.apps = true"], apps.clone()),
            (vec!["-c= features.apps=true"], apps.clone()),
            (vec!["--config=features.apps = true"], apps),
            (
                vec!["-c", "features.multi_agent_v2 = true"],
                all_off_but(&SUBAGENTS_OFF),
            ),
        ];
        assert_eq!(read_wrongly(&cases), [] as [String; 0]);
    }

    #[test]
    fn an_owners_setting_of_a_key_with_blanks_around_it_decides_that_key() {
        let web_search = all_off_but(&["-c", "web_search=\"disabled\""]);
        let cases = [
            (vec!["-c", " web_search = \"live\""], web_search.clone()),
            (vec!["--config=web_search = \"live\""], web_search),
        ];
        assert_eq!(read_wrongly(&cases), [] as [String; 0]);
    }

    #[test]
    fn an_owners_setting_of_an_unrelated_key_changes_nothing() {
        assert_eq!(
            codex_beside(&["-c", "model_reasoning_effort=high"]),
            EVERY_FAMILY_OFF
        );
    }

    #[test]
    fn the_owners_arguments_are_read_by_position() {
        for owner in [
            vec!["-C", "apps"],
            vec!["--add-dir", "apps"],
            vec!["--add-dir", "goals"],
            vec!["--", "view_image"],
            vec!["--", "--enable", "view_image"],
            vec!["-m", "gpt-5.5"],
        ] {
            assert_eq!(codex_beside(&owner), EVERY_FAMILY_OFF, "{owner:?}");
        }
    }

    #[test]
    fn a_resumed_codex_launch_turns_each_family_off_with_its_resume_words() {
        let resumed = flags_on_resume("codex", &[], &[]);
        assert_eq!(
            without(resumed, &["-c", "agents.enabled=false"]),
            without(listed(&EVERY_FAMILY_OFF), &["--no-subagents"])
        );
        assert_eq!(
            flags_on_resume("codex", &listed(&["subagents"]), &[]),
            all_off_but(&SUBAGENTS_OFF)
        );
        let tools = listed(&["Bash", "PowerShell", "Skill"]);
        assert_eq!(
            flags_on_resume("claude", &tools, &[]),
            ["--tools=Bash,PowerShell,Skill"]
        );
    }

    #[test]
    fn a_command_resumes_when_its_hosts_resume_words_come_in_order_before_any_dashes() {
        let after_the_cli =
            |line: &str| -> Vec<String> { line.split_whitespace().map(str::to_owned).collect() };
        for line in [
            "exec resume 0e6b6f0e-1111-4222-8333-444455556666 -",
            "exec resume --last",
            "-c model=o3 exec resume --last",
            "exec --skip-git-repo-check resume --last",
            "exec -m o3 resume --last",
        ] {
            assert!(resumes("codex", &after_the_cli(line)), "{line}");
        }
        for line in [
            "exec --add-dir /work -",
            "exec -",
            "",
            "resume --last",
            "resume --last exec -",
            "exec --add-dir /work -- resume",
        ] {
            assert!(!resumes("codex", &after_the_cli(line)), "{line}");
        }
        assert!(!resumes("claude", &after_the_cli("--resume s1 -p")));
    }

    #[test]
    fn a_program_starts_a_hosts_cli_by_the_name_or_another_name_its_descriptor_gives() {
        for (host, program) in [
            ("claude", "claude"),
            ("claude", "/usr/local/bin/claude"),
            ("claude", r"C:\Users\ana\bin\claude"),
            ("codex", "codex"),
            ("cursor", "agent"),
            ("cursor", "cursor-agent"),
            ("antigravity", "/opt/bin/antigravity"),
        ] {
            assert!(starts_cli(host, program), "{host}: {program}");
        }
        for (host, program) in [
            ("claude", "codex"),
            ("codex", "/usr/local/bin/claude"),
            ("claude", "run-claude"),
            ("cursor", "cursor"),
            ("claude", ""),
        ] {
            assert!(!starts_cli(host, program), "{host}: {program}");
        }
    }

    #[test]
    fn a_host_that_cannot_select_tools_is_given_no_flag() {
        for host in ["cursor", "antigravity"] {
            let tools = listed(&["Shell"]);
            assert_eq!(flags(host, &tools, &[]), [] as [String; 0], "{host}");
        }
    }

    #[test]
    fn only_a_selection_that_is_on_chooses_the_tools() {
        let on = rules(
            r#"{"agents": {"toolSelection": {"claude": {"enabled": true, "tools": ["Bash", "PowerShell", "Skill"]}, "codex": {"enabled": true, "tools": []}}}}"#,
        );
        assert_eq!(
            chosen(&on, "claude"),
            Some(listed(&["Bash", "PowerShell", "Skill"]))
        );
        assert_eq!(chosen(&on, "codex"), Some(Vec::new()));
        assert_eq!(chosen(&on, "cursor"), None);
        let unlisted = rules(r#"{"agents": {"toolSelection": {"claude": {"enabled": true}}}}"#);
        assert_eq!(chosen(&unlisted, "claude"), Some(Vec::new()));
        let off = rules(
            r#"{"agents": {"toolSelection": {"claude": {"enabled": false, "tools": ["Bash"]}, "codex": {"tools": []}}}}"#,
        );
        assert_eq!(chosen(&off, "claude"), None);
        assert_eq!(chosen(&off, "codex"), None);
        assert_eq!(chosen(&rules("{}"), "claude"), None);
    }
}
