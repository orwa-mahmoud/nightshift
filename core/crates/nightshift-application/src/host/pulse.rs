//! What the post-tool pulse does for every host: the liveness pulse, the item marks, and the
//! notices it passes to the model (the owner's messages, unanswered phone questions, the settings
//! in force, the receipt lines, a budget just spent, a standing stop-work order). Silent when there is nothing to say,
//! and never fatal: a tool call never fails because the pulse could not write.

mod cadence;
pub mod checks;
pub mod contract;
mod gone;
mod owner;
pub mod settings;
mod spending;
pub mod taken;

use crate::system::fs::OnDisk as _;
use cadence::{previous_get, report_due};
use owner::{ask_owner_notice, message_notice};
use spending::budget_check;
pub(crate) use spending::hard_budget_spent;

use crate::system::fs;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::session_words::{duration, scale};
use nightshift_domain::{budget, inbox, usage as fields};

use crate::crew::agents;
use crate::host::host_adapter::cursor_worker_id;
use crate::host::open_calls;
use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::architecture;
use crate::receipt::receipt_files;
use crate::receipt::receipt_ledger;
use crate::receipt::receipts as receipt_paths;
use crate::shift::active;
use crate::shift::gate_usage;
use crate::shift::lease;
use crate::shift::shift_history;
use crate::shift::shift_log;
use crate::shift::shift_page::{parking_entries, REVIEW_DISPOSITIONS};
use crate::shift::shift_records::{receipts, receipts_enabled, session_line};
use crate::system::clock::{epoch_now, today};
use crate::system::lock::{PidLock, SHORT_WAIT};

/// Where a pulse keeps the label of the item that comes first and that nobody took up yet.
const WAITS: &str = "waits";

/// The heading an owner's message opens with in the messages file.
pub const MESSAGE_OWNER: &str = "## Owner · ";
/// The heading an agent's reply opens with.
pub const MESSAGE_AGENT: &str = "## Agent · ";
/// What a messages file written before layout 4 calls that heading.
pub const MESSAGE_EARLIER_AGENT: &str = "## Worker · ";
/// The marker a parking-lot entry carries while the shift waits for the owner's reply.
pub const ASK_OWNER_WAITING: &str = "waiting for owner";
/// Minutes between progress notices when nothing sets it.
const PROGRESS_MINUTES_DEFAULT: i64 = 20;
/// Tokens between progress notices when nothing sets it.
const PROGRESS_TOKENS_DEFAULT: i64 = 100_000;
/// A record the pulse keeps for its next call; one that cannot be written is named on stderr and
/// never fails the tool call.
fn best<T>(result: std::io::Result<T>, what: &Path) {
    if let Err(e) = result {
        eprintln!("nightshift: {} was not updated: {e}", what.display());
    }
}

fn plain(path: Option<PathBuf>) -> Option<PathBuf> {
    path.filter(|p| is_plain_file(p))
}

fn exists(path: Option<PathBuf>) -> bool {
    path.is_some_and(|p| p.is_named())
}

fn armed(site: &Site) -> bool {
    site.path("armed").is_some_and(|a| a.holds_file())
}

/// Whether `session` owns the shift: Cursor's CLI worker once one has run, otherwise the
/// conversation the session record names. Agents never pass.
#[must_use]
pub fn owner_ok(site: &Site, session: &str) -> bool {
    if session.is_empty() {
        return false;
    }
    let worker = cursor_worker_id(site);
    if !worker.is_empty() {
        if session == worker {
            return true;
        }
        if crate::host::host_adapter::cursor_worker_ran(site) {
            return false;
        }
    }
    let record = session_line(site, 1);
    !record.is_empty() && session == record
}

/// Whether `session` has the shift: it owns it, or its stop-work order dropped the conversation
/// record and the lease still names it.
#[must_use]
pub fn holds(site: &Site, session: &str) -> bool {
    owner_ok(site, session)
        || (!session.is_empty()
            && session_line(site, 1).is_empty()
            && lease::load(site).is_some_and(|l| l.session == session))
}

/// Seconds between two activity events of one session.
const ACTIVITY_EVERY: i64 = 60;

/// Write the liveness pulse of a tool call that ended, `epoch session`, while the shift is armed,
/// has open boxes and this session owns it. `ran` says whether the call was on record: its whole
/// time was work then.
///
/// # Errors
/// The pulse file could not be written.
pub fn emit(site: &Site, session: &str, ran: bool) -> std::io::Result<()> {
    beat(site, session, ran)
}

/// The pulse of a tool call that begins now: the silence before it is judged without it. Before
/// the first call has ended there is none.
///
/// # Errors
/// The pulse file could not be written.
pub fn begin(site: &Site, session: &str) -> std::io::Result<()> {
    if crate::shift::shift_records::pulse_epoch(site).is_none() {
        return Ok(());
    }
    beat(site, session, false)
}

/// The last sign of work on the shift before `now`: the pulse of its session, or what one of its
/// agents wrote since.
fn last_work(site: &Site, pulse: i64, now: i64) -> i64 {
    let shift = site.selected_shift().unwrap_or_default();
    agents::of(site, &shift)
        .iter()
        .filter_map(|agent| agents::last_wrote(site, agent))
        .filter_map(crate::system::clock::epoch_of)
        .fold(pulse, i64::max)
        .min(now)
}

/// The silence since the pulse at `last`, a pause when it lasted longer than the session thinks
/// between two calls. The pulse is written as a call begins, so one that runs since then, or that
/// `ran` and ends now, fills it; a call of an agent fills it from its beginning.
fn silence(site: &Site, last: i64, ran: bool, now: i64) -> std::io::Result<()> {
    let window = crate::shift::idle::window(site) * 60;
    if ran || now - last <= window {
        return Ok(());
    }
    let work = open_calls::work(site);
    if work.own {
        return Ok(());
    }
    let to = work.agents.map_or(now, |since| since.min(now));
    let from = last_work(site, last, to);
    if to - from > window {
        shift_history::quiet(site, from, to)?;
    }
    Ok(())
}

fn beat(site: &Site, session: &str, ran: bool) -> std::io::Result<()> {
    if session.is_empty() || !armed(site) {
        return Ok(());
    }
    let (Some(punch_file), Some(ended), Some(pulse)) = (
        site.path("punch-list"),
        site.path("ended"),
        site.path("pulse"),
    ) else {
        return Ok(());
    };
    if !punch_file.holds_file() || is_plain_file(&ended) {
        return Ok(());
    }
    // A failed count is not zero: the session is alive either way.
    if crate::shift::punch_file::count(&punch_file, ' ').unwrap_or(1) == 0 || !holds(site, session)
    {
        return Ok(());
    }
    if pulse.is_link() {
        fs::remove_file(&pulse)?;
    }
    let now = epoch_now();
    // One activity event a minute per session is enough to tell work from a pause.
    let last = fs::read_to_string(&pulse).ok().and_then(|t| {
        let mut w = t.split_whitespace();
        let at: i64 = w.next()?.parse().ok()?;
        Some((at, w.next() == Some(session)))
    });
    if let Some((at, _)) = last {
        silence(site, at, ran, now)?;
    }
    let previous = last.filter(|(_, same)| *same).map(|(at, _)| at);
    if previous.is_none_or(|at| now - at >= ACTIVITY_EVERY) {
        let item = crate::host::usage::active(site).unwrap_or_default();
        crate::shift::events::record(
            site,
            &crate::shift::events::writer(&format!("session-{session}")),
            crate::shift::events::note(
                nightshift_domain::events::Kind::Activity,
                session,
                &item,
                "",
            ),
        );
    }
    fs::write(&pulse, format!("{now} {session}\n"))
}

/// Whether the owner wants usage measured for this session's reading: armed, no stop-work order,
/// this session owns the shift, receipts on and usage not off.
#[must_use]
pub fn usage_wanted(site: &Site, session: &str) -> bool {
    armed(site)
        && !exists(site.path("stop"))
        && owner_ok(site, session)
        && receipts_enabled(site)
        && receipts(site, "usage") != "off"
}

/// Mark every item ticked since the last mark, at this moment, and follow the item being worked,
/// under the site lock. A pulse that cannot take the lock leaves the marks to its holder; the gate
/// catches up on its next stop.
///
/// # Errors
/// A mark, pause or switch could not be written.
pub fn marks(site: &Site, session: &str, transcript: Option<&Path>) -> std::io::Result<()> {
    if !site.state().root().holds_folder() || !armed(site) || !owner_ok(site, session) {
        return Ok(());
    }
    let Some(punch_file) = site.path("punch-list").filter(|p| p.holds_file()) else {
        return Ok(());
    };
    if crate::shift::punch_file::count(&punch_file, 'x').is_none() {
        return Ok(());
    }
    let Some(lock_path) = site.path("lock") else {
        return Ok(());
    };
    let Some(_held) = PidLock::acquire(&lock_path, SHORT_WAIT) else {
        return Ok(());
    };
    if exists(site.path("stop")) {
        return Ok(());
    }
    // A pause stays open until the next tool call after work resumes.
    shift_history::worked(site)?;
    if !receipts_enabled(site) {
        return Ok(());
    }
    let transcripts: Vec<&Path> = transcript.into_iter().collect();
    gate_usage::sync(site, &transcripts)?;
    gate_usage::switch(site, &active::item(site).unwrap_or_default());
    Ok(())
}

/// How a Coordinator starts other agents, so that each is on record from its start.
pub const STARTS_AGENTS: &str = "Start every other agent through Nightshift, never with a script of your own: `ns start-agent` for an item or a review, `ns ask-agent --host <host> \"<question>\"` for one short question.";

/// Whether the contract of the shift of `site` lets its Coordinator hand work to other agents.
#[must_use]
pub fn hands_out(site: &Site) -> bool {
    contract_allows_agents(&crate::shift::punch_file::text(site))
}

/// Whether this line of a contract speaks of agents to work with: a Builder, a helper, or agents that
/// no word before them denies.
fn lets_agents(line: &str) -> bool {
    if line.contains("Builder") || line.to_lowercase().contains("helper") {
        return true;
    }
    let words = line.split(|c: char| !c.is_alphabetic());
    words
        .map(str::to_lowercase)
        .take_while(|word| !matches!(word.as_str(), "no" | "not" | "never" | "none" | "without"))
        .any(|word| word == "agents")
}

/// Whether the contract, outside HTML comments, names agents and does not say there are none.
fn contract_allows_agents(text: &str) -> bool {
    if let Some(builders) = nightshift_domain::team::Team::of(text).builders {
        return builders.at_once > 0;
    }
    let mut comment = false;
    for line in punch::contract_lines(text) {
        if line.contains("<!--") {
            comment = true;
        }
        if !comment && lets_agents(&line) {
            return true;
        }
        if line.contains("-->") {
            comment = false;
        }
    }
    false
}

/// The reminder an item gets at its start when its text says it comes after other items: that
/// line, quoted, and which of those items are still open. Nothing for an item with no such line.
fn item_order_notice(text: &str, label: &str) -> String {
    let Some(block) = punch::item_text(text, Some(label)) else {
        return String::new();
    };
    let Some((nums, quote)) = block.lines().find_map(|line| {
        nightshift_domain::item_order::on_line(line).map(|nums| {
            let quote = line.trim_start_matches([' ', '\t']);
            let quote = quote.strip_prefix("- ").unwrap_or(quote);
            (nums, quote.trim_end_matches([' ', '\t']).to_owned())
        })
    }) else {
        return String::new();
    };
    let items = punch::items(text);
    let is_open = |number: &u64| {
        usize::try_from(*number)
            .ok()
            .and_then(|number| punch::numbered(&items, number))
            .and_then(|item| items.iter().position(|i| i == item))
            .is_some_and(|nth| punch::item_is_open_work(text, nth, &items[nth]))
    };
    let still: Vec<u64> = nums.iter().copied().filter(is_open).collect();
    let quote = if quote.chars().count() > 200 {
        format!("{}...", quote.chars().take(197).collect::<String>())
    } else {
        quote
    };
    let state = match still.as_slice() {
        [] if nums.len() == 1 => "it is ticked".to_owned(),
        [] => "all of them are ticked".to_owned(),
        [one] => format!("item {one} is still open"),
        many => {
            let last = many.len() - 1;
            let head: Vec<String> = many[..last].iter().map(u64::to_string).collect();
            format!(
                "items {} and {} are still open",
                head.join(", "),
                many[last]
            )
        }
    };
    format!("order: this item says \"{quote}\" — {state}.")
}

fn strip_dot(s: &mut String) {
    if s.ends_with('.') {
        s.pop();
    }
}

/// The value of an item's `- <field>: <value>` bullet, one indented under its title line.
fn bullet<'a>(block: &'a str, field: &str) -> Option<&'a str> {
    block.lines().skip(1).find_map(|line| {
        let rest = line.trim_start_matches([' ', '\t']);
        if line.len() == rest.len() {
            return None;
        }
        let after = rest.strip_prefix('-')?;
        if !after.starts_with([' ', '\t']) {
            return None;
        }
        after
            .trim_start()
            .strip_prefix(field)?
            .strip_prefix(':')
            .map(str::trim)
    })
}

/// The receipt template an item that names none follows, and whose it is: the owner's
/// `receipts.templatePath`, else the receipt the profile in force picks; empty when neither names
/// one, so the shipped sections are written. A key the receipts catalog does not hold is named in
/// `unheld`.
fn shift_receipt_template(site: &Site, unheld: &mut Vec<String>) -> (String, &'static str) {
    let owner = receipts(site, "templatePath");
    if !owner.is_empty() {
        return (site.stored_name(&owner), "the owner's template");
    }
    match crate::rules::profile::project_entry(site, "receipts", "ns pulse") {
        Some((_, Some(file))) => (
            file.to_string_lossy().into_owned(),
            "the profile's receipt template",
        ),
        Some((key, None)) => {
            unheld.push(format!("the profile names the receipt template {key}"));
            (String::new(), "the owner's template")
        }
        None => (String::new(), "the owner's template"),
    }
}

/// The approach clause on an item-start notice: the sections to write, or the template to follow
/// (the item's own `- Receipt: <key>` entry of the receipts catalog, else the owner's), where large
/// evidence goes when the item or the shift asks for evidence, and the file each of the item's
/// evidence kinds asks for.
fn receipt_sections(site: &Site, label: &str) -> String {
    let base = receipt_paths::base(site, label, None);
    let block = punch::item_text(&crate::shift::punch_file::text(site), Some(label));
    let evidence = block.as_deref().and_then(|b| bullet(b, "Evidence"));
    let asked = evidence.is_some();
    let shift_default = if asked {
        String::new()
    } else {
        receipts(site, "evidence.default")
    };
    let folder = if asked || !shift_default.is_empty() {
        format!("{}/{base}/", site.name("receipts"))
    } else {
        String::new()
    };
    let named = block
        .as_deref()
        .and_then(|b| bullet(b, "Receipt"))
        .filter(|key| !key.is_empty());
    let mut unheld = Vec::new();
    let held = named.and_then(|key| {
        let file = crate::rules::catalog::entry_in_force(site, "receipts", key);
        if file.is_none() {
            unheld.push(format!("the item names the receipt template {key}"));
        }
        file
    });
    let (template, whose) = match held {
        Some(file) => (
            file.to_string_lossy().into_owned(),
            "the item's receipt template",
        ),
        None => shift_receipt_template(site, &mut unheld),
    };
    let mut out = String::new();
    if !unheld.is_empty() {
        nightshift_domain::put!(
            out,
            "{}, which the receipts catalog does not hold, so ",
            unheld.join(" and ")
        );
    }
    match (template.is_empty(), folder.is_empty()) {
        (true, true) => {
            out.push_str("sections: What was delivered · Why · Tried and rejected · Verification · Not verified · Check it yourself · Outputs.");
            return out;
        }
        (true, false) => out.push_str("sections: What was delivered · Why · Tried and rejected · Verification · Not verified · Evidence · Check it yourself · Outputs"),
        (false, true) => {
            nightshift_domain::put!(out, "follow {whose} at {template}");
            return out;
        }
        (false, false) => nightshift_domain::put!(
            out,
            "follow {whose} at {template}, linking the evidence wherever that template puts it"
        ),
    }
    if !shift_default.is_empty() {
        nightshift_domain::put!(
            out,
            "; the shift asks every item for this evidence: {shift_default}"
        );
    }
    nightshift_domain::put!(
        out,
        "; short evidence inline, large files in {folder} linked relatively, and evidence that could not be produced written as `unavailable — <reason>`."
    );
    let wants = evidence.map_or_else(Vec::new, |line| {
        crate::receipt::evidence::kind_wants(site, line)
    });
    if !wants.is_empty() {
        strip_dot(&mut out);
        nightshift_domain::put!(out, "; {}.", wants.join("; "));
    }
    out
}

/// What a Builder or a Judge of an item's competition is told in place of the receipt notice: the
/// item's receipt is the coordinator's, so a candidate's Builder writes its own account and a Judge
/// votes. `None` for everyone else.
fn competition_line(site: &Site, label: &str) -> Option<String> {
    use nightshift_domain::shift_records::AgentRole;
    let (role, parent, item) = crate::crew::competition::role_of(site)?;
    match role {
        AgentRole::Candidate(number) => {
            let base = receipt_paths::base(site, label, None);
            Some(format!(
                "competition: you build candidate {number} of item {label}. The item's receipt is the coordinator's: do not write it. Write your own account (what you built, the checks you ran with their results, what you did not verify) in {}/{base}/{}, commit your work on this branch, never tick the item, then stop.",
                site.name("receipts"),
                crate::crew::competition::account_name(number)
            ))
        }
        AgentRole::Judge(number) => Some(format!(
            "competition: you are judge {number} of the candidates for item {label}. Change no file of the work and write no receipt. Compare them against the item's criteria, checks and evidence. {} Then stop.",
            crate::crew::judging::orders(site, &parent, &item, number)
        )),
        AgentRole::Builder | AgentRole::Review(_) => None,
    }
}

/// What the coordinator is told about an item that holds a competition.
fn competition_notice(text: &str, label: &str) -> Option<String> {
    let plan = nightshift_domain::competition::of_label(text, label)?;
    let id = punch::items(text)
        .into_iter()
        .find(|i| i.label == label)
        .map(|i| i.id)
        .filter(|id| !id.is_empty())?;
    Some(format!(
        "this item is a competition of {} candidates, {}, judged by {}{}: do not build it yourself; start them with `ns competition start --item {id}`, carry on with other items while they work, and follow Competitions in the Agents section of the nightshift skill for the verdict, the merge and the tick",
        plan.count,
        plan.pace.words(),
        plan.judge.words(),
        plan.judging
            .as_ref()
            .ok()
            .filter(|s| s.is_vote())
            .map_or_default(|s| format!(" in {}", s.words()))
    ))
}

/// The notice for an item that has just started.
fn start_line(site: &Site, label: &str) -> String {
    if let Some(line) = competition_line(site, label) {
        return line;
    }
    let text = crate::shift::punch_file::text(site);
    let mut sections = receipt_sections(site, label);
    let diagram = architecture::notice(site);
    if !diagram.is_empty() {
        strip_dot(&mut sections);
        nightshift_domain::put!(sections, "; {diagram}.");
    }
    if receipts(site, "templatePath").is_empty() {
        strip_dot(&mut sections);
        let look = if architecture::own_pictures(site) {
            " when you run `ns pages`: look at yours, and draw your own where it does not explain the change well"
        } else {
            ""
        };
        nightshift_domain::put!(
            sections,
            "; if this item changes a database, write database.md in its receipt folder under {} and add a Database changes section after Verification, as the database-changes guide of the nightshift skill says; Nightshift draws the diagrams from that file{look}.",
            site.name("receipts")
        );
    }
    let agent_run = agents::is_agent(site);
    if !agent_run && hands_out(site) {
        strip_dot(&mut sections);
        nightshift_domain::put!(sections, "; the contract allows Builders: before you start it, hand any open item that touches other files and needs nothing from this one to a Builder with `ns start-agent --item <id> --host <host>`, then merge, gate and tick it as the Agents section of the nightshift skill says. {STARTS_AGENTS}");
    }
    let criteria = nightshift_domain::done_criteria::of_label(&text, label).len();
    if criteria > 0 {
        strip_dot(&mut sections);
        nightshift_domain::put!(
            sections,
            "; this item lists {criteria} done criteria: answer each by its number in a Done criteria section placed first in the receipt, as met, not met or not checked, with the check or evidence that shows it."
        );
    }
    let order = item_order_notice(&text, label);
    if !order.is_empty() {
        strip_dot(&mut sections);
        nightshift_domain::put!(sections, "; {order}");
    }
    if let Some(competition) = competition_notice(&text, label).filter(|_| !agent_run) {
        strip_dot(&mut sections);
        nightshift_domain::put!(sections, "; {competition}.");
    }
    format!(
        "receipts: item {label} started — open {}/{}.md with one paragraph on the approach; {sections}",
        site.name("receipts"),
        receipt_paths::base(site, label, None)
    )
}

fn tick_line(site: &Site, label: &str) -> String {
    format!(
        "receipts: item {label} is ticked — if {}/{}.md has no closing paragraph yet, write it now, before starting the next item.",
        site.name("receipts"),
        receipt_paths::base(site, label, None)
    )
}

fn cadence_line(site: &Site, label: &str) -> String {
    format!(
        "receipts: progress update due for {label} — refresh the progress paragraph in {}/{}.md: where it stands, what is left.",
        site.name("receipts"),
        receipt_paths::base(site, label, None)
    )
}

/// The start, tick and cadence lines for this pulse, each once for a change. Records what this
/// pulse saw for the next one.
fn receipts_notice(site: &Site) -> Option<String> {
    if !armed(site) || !receipts_enabled(site) {
        return None;
    }
    let dir = site.path("usage")?;
    // An agent that makes several calls at once runs a pulse for each: one tells it of the change,
    // and the others read what that one saw. One that cannot wait leaves it to the next pulse.
    let _one_at_a_time = PidLock::acquire(&site.path("lock")?, SHORT_WAIT)?;
    let prev_active = previous_get(&dir, "active").unwrap_or_default();
    let prev_ticked: usize = previous_get(&dir, "ticked")
        .filter(|t| nightshift_domain::words::is_digits(t))
        .and_then(|t| t.parse().ok())
        .unwrap_or(0);
    let active = active::item(site).unwrap_or_default();
    let ticked = site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::count(&p, 'x'))
        .unwrap_or(0);
    let labels_file = dir.join("previous-ticked");
    let now_file = dir.join(".ticked-now");
    best(fs::create_dir_all(&dir), &dir);
    let now_labels: Vec<String> = punch::items(&crate::shift::punch_file::text(site))
        .into_iter()
        .filter(|i| i.state == ItemState::Ticked)
        .map(|i| i.label)
        .collect();
    let now_text: String = now_labels.iter().fold(String::new(), |mut a, l| {
        a.push_str(l);
        a.push('\n');
        a
    });
    best(fs::write(&now_file, &now_text), &now_file);
    let mut lines: Vec<String> = Vec::new();
    // Only the Coordinator ticks, so an item's closing words are never an agent's to write.
    if ticked > prev_ticked && !agents::is_agent(site) {
        lines.extend(new_tick_lines(site, &labels_file, &now_labels));
    }
    let comes = !active.is_empty() && active != prev_active;
    if comes {
        lines.push(comes_line(site, &active));
    }
    // An item can come first in the list long before anybody takes it up.
    let waits = previous_get(&dir, WAITS).is_some_and(|label| label == active);
    let taken_up = active.is_empty() || active::is_taken_up(site, &active);
    if taken_up && (comes || waits) {
        log_start(site, &active);
    }
    // A Builder and a Judge in a competition keep no receipt of their own to report progress in.
    let competing =
        crate::crew::competition::role_of(site).is_some_and(|(role, _, _)| role.number().is_some());
    if let Some(due) = report_due(site).filter(|_| !competing) {
        lines.push(due);
    }
    let waiting = if taken_up { "" } else { active.as_str() };
    remember_pulse(&dir, (&active, ticked, waiting), &now_file, &labels_file);
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// A tick line for each ticked label that the last pulse's list at `labels_file` did not hold.
fn new_tick_lines(site: &Site, labels_file: &Path, now_labels: &[String]) -> Vec<String> {
    let before = if is_plain_file(labels_file) {
        fs::read_to_string(labels_file).unwrap_or_default()
    } else {
        String::new()
    };
    now_labels
        .iter()
        .filter(|l| !l.is_empty() && !before.lines().any(|b| b == l.as_str()))
        .map(|label| tick_line(site, label))
        .collect()
}

/// What the agent is told of the item now `active`, its receipt label tracked first: an item
/// carried from an earlier shift may have been renumbered or retitled since.
fn comes_line(site: &Site, active: &str) -> String {
    if let Err(e) =
        receipt_files::track_label(&receipt_paths::path(site, active, None), active, &today())
    {
        eprintln!("nightshift: the receipt label was not tracked: {e}");
    }
    start_line(site, active)
}

/// The shift log records that the item `active` was taken up, so the shift's timeline shows the item
/// in hand while it is worked, not only once its session is counted.
fn log_start(site: &Site, active: &str) {
    if let Some(number) = active
        .split_once('.')
        .map(|(n, _)| n)
        .filter(|n| nightshift_domain::words::is_digits(n))
    {
        if let Err(e) = shift_log::append(site, &format!("item {number} started")) {
            eprintln!("nightshift: the shift log did not take item {number}'s start: {e}");
        }
    }
}

/// What this pulse saw, kept in `dir` for the next one: the active item, the ticked count and the
/// active item's label again in `waiting` while nobody took it up, and the ticked labels at
/// `now_file` moved to `labels_file`.
fn remember_pulse(
    dir: &Path,
    (active, ticked, waiting): (&str, usize, &str),
    now_file: &Path,
    labels_file: &Path,
) {
    if !dir.is_link() && fs::create_dir_all(dir).is_ok() {
        let previous = dir.join("previous-pulse");
        if previous.is_link() {
            best(fs::remove_file(&previous), &previous);
        }
        let mut seen = format!("active\t{active}\nticked\t{ticked}\n");
        if !waiting.is_empty() {
            nightshift_domain::put!(seen, "{WAITS}\t{waiting}\n");
        }
        best(fs::write(&previous, seen), &previous);
    }
    if labels_file.is_link() {
        best(fs::remove_file(labels_file), labels_file);
    }
    if dir.holds_folder() && !dir.is_link() {
        best(fs::rename(now_file, labels_file), labels_file);
    }
}

/// Every notice for the session that owns the shift: an agent that is gone, messages, unanswered phone questions, the
/// receipt lines, then a budget just spent.
fn notices(site: &Site, session: &str, host: &str) -> String {
    let when = |holds: bool, notice: &dyn Fn(&Site) -> String| {
        if holds {
            notice(site)
        } else {
            String::new()
        }
    };
    let receipts_part = receipts_notice(site).unwrap_or_default();
    let budget_part = budget_check(site).unwrap_or_default();
    let agent = agents::is_agent(site);
    let works = armed(site) && !exists(site.path("stop"));
    let coordinates = works && !agent;
    let checks_part = when(coordinates, &checks::notice);
    let contract_part = when(works, &|site| contract::notice(site, session, host));
    let settings_part = when(works, &|site| settings::notice(site, agent));
    let gone_part = when(coordinates, &gone::notice);
    let worktrees = when(coordinates, &crate::checkout::worktree_choice::notice);
    let taken_part = when(coordinates, &taken::notice);
    let messages = message_notice(site);
    let ask = ask_owner_notice(site);
    // A question or a request on a receipt, of this shift or an earlier one, reaches the shift.
    let comments = when(works, &crate::crew::reviews::notice);
    // A person's choice among an item's candidates reaches the shift that merges it.
    let verdicts = when(works, &crate::crew::competition::notice);
    [
        gone_part,
        worktrees,
        taken_part,
        messages,
        ask,
        comments,
        verdicts,
        contract_part,
        settings_part,
        receipts_part,
        checks_part,
        budget_part,
    ]
    .into_iter()
    .filter(|p| !p.is_empty())
    .collect::<Vec<_>>()
    .join("\n")
}

/// The notice for a stop-work order standing on a shift that has not ended, for the session that
/// owns the shift or a worker holding its lease. Nothing for anyone else.
#[must_use]
pub fn stop_notice(site: &Site, session: &str, host: &str) -> String {
    let (Some(stop), Some(ended)) = (site.path("stop"), site.path("ended")) else {
        return String::new();
    };
    if !is_plain_file(&stop) || is_plain_file(&ended) {
        return String::new();
    }
    let nonce = crate::system::env::var("NIGHTSHIFT_LEASE_NONCE").unwrap_or_default();
    let generation = crate::system::env::var("NIGHTSHIFT_LEASE_GENERATION").unwrap_or_default();
    let worker = !nonce.is_empty()
        && !generation.is_empty()
        && lease::load(site).is_some_and(|l| {
            l.host == host && l.generation.to_string() == generation && l.nonce == nonce
        });
    if !owner_ok(site, session) && !worker {
        return String::new();
    }
    "A stop-work order is in place for this shift. Start nothing new: commit the work in hand as a wip: commit (in artifact mode, mark the item's receipt in progress), add one handover line to the shift log, and end your turn.".into()
}

/// The owner's messages the shift has not read when it is about to end, with what to do about them,
/// and marks them read; empty when there are none.
#[must_use]
pub fn last_messages(site: &Site) -> String {
    let notice = message_notice(site);
    if notice.is_empty() {
        return notice;
    }
    format!("DO NOT STOP — {notice} Carry out what they ask in this shift, then end your turn.")
}

/// What this pulse tells this session: a standing stop-work order first, then, for the session
/// that owns the shift, every other notice.
#[must_use]
pub fn notices_for(site: &Site, session: &str, host: &str) -> String {
    let stop = stop_notice(site, session, host);
    let rest = if owner_ok(site, session) {
        notices(site, session, host)
    } else {
        String::new()
    };
    match (stop.is_empty(), rest.is_empty()) {
        (false, false) => format!("{stop}\n{rest}"),
        _ => format!("{stop}{rest}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "# P\n\n## Items\n\n- [ ] **1. One.**\n- [x] **2. Two.**\n- [ ] **3. Three.**\n  - After items 1 to 2.\n- [ ] **4. Four.**\n  - after items 1, 2 and 3\n";

    /// Titles with no number of their own: an item is called by its place.
    const PLACES: &str = "# P\n\n## Items\n\n- [x] **One.**\n- [ ] **Two.**\n- [ ] **Three.**\n  - After items 1 to 2.\n";

    #[test]
    fn an_item_names_its_receipt_template_in_a_bullet_of_its_own() {
        let block =
            "- [ ] **2. Tidy the logs.**\n  - Receipt: release/notes\n  - Evidence: before.png";
        assert_eq!(bullet(block, "Receipt"), Some("release/notes"));
        assert_eq!(
            bullet("- [ ] **2. Tidy.**\n  - Evidence: a.png", "Receipt"),
            None
        );
        assert_eq!(
            bullet("- [ ] **Receipt: in the title, not a bullet.**", "Receipt"),
            None
        );
    }

    #[test]
    fn the_order_notice_names_the_items_still_open() {
        assert_eq!(
            item_order_notice(LIST, "3. Three."),
            "order: this item says \"After items 1 to 2.\" — item 1 is still open."
        );
        assert_eq!(
            item_order_notice(LIST, "4. Four."),
            "order: this item says \"after items 1, 2 and 3\" — items 1 and 3 are still open."
        );
        assert_eq!(item_order_notice(LIST, "1. One."), "");
        assert_eq!(
            item_order_notice(PLACES, "Three."),
            "order: this item says \"After items 1 to 2.\" — item 2 is still open."
        );
    }

    #[test]
    fn an_item_with_a_competition_is_named_with_the_command_that_starts_them() {
        let list = "## Items\n\n- [ ] **1. Speed up.** <!-- id: aa11 -->\n  - Candidates: 3, one after the other\n  - Judge: person\n- [ ] **2. Tidy.** <!-- id: bb22 -->\n";
        let said = competition_notice(list, "1. Speed up.").expect("the item is set");
        assert!(
            said.starts_with("this item is a competition of 3 candidates, one after the other, judged by person: do not build it yourself; start them with `ns competition start --item aa11`"),
            "{said}"
        );
        assert_eq!(competition_notice(list, "2. Tidy."), None);
    }

    #[test]
    fn agents_named_in_a_comment_do_not_count() {
        assert!(contract_allows_agents(
            "# P\n\nUse one helper.\n\n## Items\n"
        ));
        assert!(contract_allows_agents(
            "# P\n\nUse as many Cursor agents as the work needs.\n\n## Items\n"
        ));
        assert!(!contract_allows_agents(
            "# P\n\nWork alone: no other agents.\n\n## Items\n"
        ));
        assert!(!contract_allows_agents(
            "# P\n\n<!-- a helper\nline -->\n\n## Items\n"
        ));
    }
}
