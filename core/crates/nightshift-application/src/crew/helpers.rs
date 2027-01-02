//! The agents at work on a shift that Nightshift did not start, each kept in a record of its own.
//! They are found in what a shift leaves anyway: the commands its conversations run, the processes
//! below those conversations, and the transcripts of their subagents. Nothing is asked of an agent
//! and nothing is refused. What none of the three shows is not known: a program on another computer,
//! or one that a script starts and that ends between two looks.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::asked_agent::tokens_told;
use nightshift_domain::helpers::{self, task_line, Ended, Helper, Noticed};
use nightshift_domain::punch::{self, Item};
use nightshift_domain::shift_records::Tokens;
use nightshift_domain::subagent;
use nightshift_domain::usage_read;
use nightshift_domain::usage_scan;

use crate::crew::agents;
use crate::crew::subagent_work;
use crate::host::asked_agent::{self, Asked};
use crate::host::hosts;
use crate::host::limits;
use crate::host::turn;
use crate::host::usage;
use crate::project::site::Site;
use crate::record::record_files;
use crate::rules::rule_change::of_shift;
use crate::shift::lease;
use crate::shift::punch_file;
use crate::shift::shift_records::{recorded_host, session_line};
use crate::system::clock::epoch_now;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::{self, Alive, Row};
use crate::system::write;

/// The layout key of the folder the records are in.
pub const RECORDS: &str = "helpers";
/// Nightshift's own program: what stands below it Nightshift started.
const NIGHTSHIFT: &str = "ns";
/// The variable that names the shift, or its agent, a command works on.
const SHIFT_ENV: &str = "NIGHTSHIFT_SHIFT";
/// How long before its command's record a process may read as started, in seconds: both are whole.
const BEFORE: i64 = 2;
/// How long after its command came back a process may still begin, in seconds: a command that leaves
/// an agent in the background is over before that agent's program runs.
const AFTER: i64 = 15;
/// How long a command's agent is waited for before it counts as one that never began, in seconds.
const BEGINS_WITHIN: i64 = 60;
/// The most of a transcript that is read to know when it began.
const HEAD: u64 = 64 * 1024;

/// Keeps the record of `helper`, or replaces it.
///
/// # Errors
/// It cannot be written, or this layout keeps none.
pub fn keep(site: &Site, helper: &Helper) -> io::Result<()> {
    let folder = folder(site).ok_or_else(|| io::Error::other("this layout keeps no helpers"))?;
    match fs::create_dir(&folder) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    write::replace(&folder.join(&helper.key), &helper.text())
}

/// Says that the agent on the record `key` ended at `to`, and how.
///
/// # Errors
/// The record cannot be read or written.
pub fn close(site: &Site, key: &str, to: i64, ended: Ended, tokens: Option<u64>) -> io::Result<()> {
    let Some(helper) = of(site, key)? else {
        return Ok(());
    };
    keep(
        site,
        &Helper {
            to: Some(to.max(helper.from)),
            ended: Some(ended),
            tokens: tokens.or(helper.tokens),
            ..helper
        },
    )
}

/// The records are the shift's own, whichever of its agents a helper worked for.
fn folder(site: &Site) -> Option<PathBuf> {
    of_shift(site).path(RECORDS)
}

fn of(site: &Site, key: &str) -> io::Result<Option<Helper>> {
    let Some(folder) = folder(site) else {
        return Ok(None);
    };
    let text = record_files::text(&folder.join(key))?;
    Ok(text.and_then(|text| Helper::parse(key, &text)))
}

/// Every helper on the shift's record, the first to begin first.
///
/// # Errors
/// A record is there and cannot be read.
pub fn all(site: &Site) -> io::Result<Vec<Helper>> {
    match (folder(site), of_shift(site).path("shift-log")) {
        (Some(folder), Some(log)) => kept_in(&folder, &log),
        _ => Ok(Vec::new()),
    }
}

/// Every helper on record in `folder`, a filed shift's too, the first to begin first. `log` is the
/// log of the same shift: a record of a program it says Nightshift launched is none of a helper.
///
/// # Errors
/// A record or the log is there and cannot be read.
pub fn kept_in(folder: &Path, log: &Path) -> io::Result<Vec<Helper>> {
    if !folder.holds_folder() {
        return Ok(Vec::new());
    }
    let (_, files) = record_files::entries(folder)?;
    let mut found = Vec::new();
    for key in files {
        let text = record_files::text(&folder.join(&key))?;
        found.extend(text.and_then(|text| Helper::parse(&key, &text)));
    }
    if found.iter().any(|one| one.noticed == Noticed::Process) {
        let log = record_files::text(log)?.unwrap_or_default();
        helpers::leave_out_launched(&mut found, &log);
    }
    found.sort_by(|a, b| (a.from, &a.key).cmp(&(b.from, &b.key)));
    Ok(found)
}

/// The helpers that work on the shift now.
///
/// # Errors
/// A record is there and cannot be read.
pub fn at_work(site: &Site) -> io::Result<Vec<Helper>> {
    let mut found = all(site)?;
    found.retain(|helper| works(site, helper));
    Ok(found)
}

/// Whether `helper` works now. A process that is gone does not, before a look says so on its record.
#[must_use]
pub fn works(site: &Site, helper: &Helper) -> bool {
    helper.to.is_none() && of_shift(site).is_live() && !is_gone(site, helper)
}

fn is_gone(site: &Site, helper: &Helper) -> bool {
    helper
        .process
        .as_ref()
        .is_some_and(|(pid, start)| site.processes().recorded(&pid.to_string(), start) == Alive::No)
}

/// The shift's items.
fn items(site: &Site) -> Vec<Item> {
    punch::items(&punch_file::text(&of_shift(site)))
}

/// The item the agent whose run is `site` was given; `None` for the shift's own conversation.
fn given(site: &Site) -> Option<String> {
    site.parent_shift()?;
    let item = site.layout().agent_field(&site.selected_shift()?, "item")?;
    Some(item).filter(|item| !item.is_empty())
}

/// The item `text` names, when it names one alone.
fn named(text: &str, items: &[Item]) -> Option<String> {
    helpers::item_named(text, items).map(str::to_owned)
}

/// `id` as a record's key holds it: letters, digits and dashes.
fn plain(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// One tool call that runs a shell command in a conversation of the shift.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    /// The host's own id for it.
    pub id: &'a str,
    pub command: &'a str,
}

impl Call<'_> {
    /// The key of the record of its agent `n`: the same call names the same record when it ends.
    fn key(&self, n: usize) -> String {
        format!("c-{}-{n}", plain(self.id))
    }

    fn asks(&self) -> Vec<Asked> {
        // Most commands name no agent at all, and are not read word by word.
        let may = asked_agent::programs().any(|program| self.command.contains(program));
        if may && !self.id.is_empty() {
            asked_agent::in_command(self.command)
        } else {
            Vec::new()
        }
    }

    fn helper(&self, n: usize, asked: Asked, item: Option<String>, from: i64) -> Helper {
        Helper {
            key: self.key(n),
            noticed: Noticed::Command,
            host: asked.host,
            model: asked.model,
            name: None,
            task: asked.asked.as_deref().and_then(task_line),
            item,
            from,
            to: None,
            ended: None,
            agents: 1,
            working: None,
            tokens: None,
            usage: None,
            process: None,
        }
    }
}

/// Keeps a record of each agent that the command of `call` asks, as the command begins. `site` is
/// the run whose conversation makes it.
///
/// # Errors
/// A record cannot be written.
pub fn begun(site: &Site, call: Call<'_>) -> io::Result<()> {
    let asks = call.asks();
    if asks.is_empty() {
        return Ok(());
    }
    let item = given(site).or_else(|| named(call.command, &items(site)));
    let now = epoch_now();
    for (n, asked) in asks.into_iter().enumerate() {
        keep(site, &call.helper(n, asked, item.clone(), now))?;
    }
    Ok(())
}

/// What a tool call that is over left.
#[derive(Debug, Clone, Copy)]
pub struct Left<'a> {
    pub ended: Ended,
    pub output: &'a str,
    /// How long it took in seconds, where the host says.
    pub took: Option<i64>,
}

/// Ends the record of each agent that the command of `call` asked, now that the command is over. One
/// whose process still runs was left in the background, and goes on.
///
/// # Errors
/// A record cannot be read or written.
pub fn over(site: &Site, call: Call<'_>, left: Left<'_>) -> io::Result<()> {
    let asks = call.asks();
    if asks.is_empty() {
        return Ok(());
    }
    let now = epoch_now();
    // Which of them still run is known only by their processes.
    look_at_processes(&of_shift(site))?;
    let told = tokens_told(left.output).filter(|_| asks.len() == 1);
    for (n, asked) in asks.into_iter().enumerate() {
        let known = of(site, &call.key(n))?;
        if known
            .as_ref()
            .is_some_and(|helper| helper.process.is_some() && !is_gone(site, helper))
        {
            continue;
        }
        let helper = known.unwrap_or_else(|| {
            let item = given(site).or_else(|| named(call.command, &items(site)));
            call.helper(n, asked, item, now - left.took.unwrap_or(0))
        });
        keep(
            site,
            &Helper {
                to: Some(helper.to.unwrap_or(now)),
                ended: Some(left.ended),
                tokens: told.or(helper.tokens),
                ..helper
            },
        )?;
    }
    Ok(())
}

/// One short question put to another agent through Nightshift.
#[derive(Debug, Clone, Copy)]
pub struct Question<'a> {
    pub host: &'a str,
    pub model: &'a str,
    /// The item it was said to be about.
    pub item: &'a str,
    pub words: &'a str,
    /// The process that answers it.
    pub pid: u32,
}

/// Keeps a record of the agent that answers `question`, and returns its key. `site` is the run whose
/// conversation asks.
///
/// # Errors
/// The record cannot be written.
pub fn questioned(site: &Site, question: &Question<'_>) -> io::Result<String> {
    let from = epoch_now();
    let key = format!("q-{from}-{}", question.pid);
    let said = |words: &str| Some(words.to_owned()).filter(|words| !words.is_empty());
    let item = said(question.item)
        .or_else(|| named(question.words, &items(site)))
        .or_else(|| given(site));
    let start = process::start_time(&question.pid.to_string());
    keep(
        site,
        &Helper {
            key: key.clone(),
            noticed: Noticed::Question,
            host: question.host.to_owned(),
            model: said(question.model),
            name: None,
            task: task_line(question.words),
            item,
            from,
            to: None,
            ended: None,
            agents: 1,
            working: None,
            tokens: None,
            usage: None,
            process: Some((question.pid, start)).filter(|(_, start)| !start.is_empty()),
        },
    )?;
    Ok(key)
}

/// Agents that a conversation of the shift had at work and tells of once they are over.
pub struct Told<'a> {
    pub host: &'a str,
    pub model: &'a str,
    pub item: &'a str,
    pub task: &'a str,
    pub agents: u64,
    pub from: i64,
    pub to: i64,
    pub working: Option<u64>,
    pub usage: Option<Tokens>,
    /// The process that tells of them, which names the record.
    pub pid: u32,
}

/// Keeps one record of the agents `told` of, and returns its key.
///
/// # Errors
/// The record cannot be written.
pub fn told(site: &Site, told: &Told<'_>) -> io::Result<String> {
    let said = |words: &str| Some(words.to_owned()).filter(|words| !words.is_empty());
    let key = format!("t-{}-{}", told.from, told.pid);
    keep(
        site,
        &Helper {
            key: key.clone(),
            noticed: Noticed::Told,
            host: told.host.to_owned(),
            model: said(told.model),
            name: None,
            task: task_line(told.task),
            item: said(told.item).or_else(|| named(told.task, &items(site))),
            from: told.from,
            to: Some(told.to),
            ended: Some(Ended::Finished),
            agents: told.agents,
            working: told.working,
            tokens: told.usage.map(Tokens::whole),
            usage: told.usage,
            process: None,
        },
    )?;
    Ok(key)
}

/// Ends the record `key` of a question that is over.
///
/// # Errors
/// The record cannot be read or written.
pub fn answered(site: &Site, key: &str, ended: Ended, tokens: Option<u64>) -> io::Result<()> {
    close(site, key, epoch_now(), ended, tokens)
}

/// Looks for the helpers that work on the shift now, and ends the records of those that are gone.
///
/// # Errors
/// A record cannot be read or written.
pub fn look(site: &Site) -> io::Result<()> {
    let site = of_shift(site);
    if !site.is_live() {
        return Ok(());
    }
    look_at_processes(&site)?;
    look_at_subagents(&site)
}

/// A conversation of the shift: the run it works in, and the ids and processes that are its own.
struct Seat {
    run: Site,
    item: Option<String>,
    session: String,
    pids: Vec<u32>,
    /// What Nightshift started for it, when it did.
    launched: Option<Launched>,
}

/// The process Nightshift started an agent by. The agent's own program is this one or, where this
/// one waits for it and records how it ended, the one below it.
struct Launched {
    pid: u32,
    /// The host the agent was started on.
    host: String,
}

/// Every conversation at work on the shift, its Coordinator's first. A subagent works in the one that
/// started it.
fn seats(site: &Site) -> Vec<Seat> {
    let shift = site.selected_shift().unwrap_or_default();
    let agents = agents::of(site, &shift)
        .into_iter()
        .filter(|agent| agents::subagent(site, agent).is_none())
        .map(|agent| site.for_shift(&agent));
    std::iter::once(site.clone())
        .chain(agents)
        .map(|run| {
            let leased = lease::load(&run);
            let session = leased
                .as_ref()
                .map(|lease| lease.session.clone())
                .filter(|session| !session.is_empty())
                .unwrap_or_else(|| session_line(&run, 1));
            let of_agent = |name| agents::worker_result(site, &run.selected_shift()?, name);
            // A conversation a person opened holds its lease without a nonce.
            let launched = leased
                .as_ref()
                .filter(|lease| !lease.nonce.is_empty())
                .map(|lease| (lease.pid.clone(), lease.host.clone()))
                .or_else(|| of_agent("pid").zip(of_agent("host")))
                .and_then(|(pid, host)| {
                    let pid = pid.trim().parse().ok()?;
                    Some(Launched { pid, host })
                });
            let pids = leased
                .map(|lease| (lease.pid, lease.start))
                .into_iter()
                .chain([(session_line(&run, 3), session_line(&run, 4))])
                .filter(|(pid, start)| {
                    !start.is_empty() && site.processes().recorded(pid.trim(), start) == Alive::Yes
                })
                .map(|(pid, _)| pid)
                // A program of the owner's records when it began in words of its own.
                .chain(of_agent("pid").filter(|_| is_agent_at_work(site, &run)))
                .filter_map(|pid| pid.trim().parse().ok())
                .collect();
            Seat {
                item: given(&run),
                session,
                pids,
                launched,
                run,
            }
        })
        .collect()
}

/// Whether `run` is that of an agent of the shift, and it works now.
fn is_agent_at_work(site: &Site, run: &Site) -> bool {
    run.parent_shift().is_some()
        && run
            .selected_shift()
            .is_some_and(|agent| agents::at_work(site, &agent))
}

/// A process that answers one request, as it is now.
struct Found<'a> {
    row: &'a Row,
    asked: Asked,
    line: &'a str,
}

/// Where the process `found` belongs among `seats`.
enum Place<'a> {
    Of(&'a Seat),
    /// Nightshift started it, or it is a seat itself or the program of one.
    Known,
    /// Nothing above it says.
    Loose,
}

/// Where `one` of the processes `found` belongs.
fn place<'a>(table: &[Row], found: &[Found<'_>], one: &Found<'_>, seats: &'a [Seat]) -> Place<'a> {
    let is_seat = |pid: u32| seats.iter().find(|seat| seat.pids.contains(&pid));
    if is_seat(one.row.pid).is_some() {
        return Place::Known;
    }
    // Whether an agent's program stands above it: then that one started it.
    let mut is_below_agent = false;
    for up in process::parents(table, one.row.pid) {
        is_below_agent |= found.iter().any(|other| other.row.pid == up.pid);
        if let Some(seat) = is_seat(up.pid) {
            return if !is_below_agent && is_own_program(one, up.pid, seat) {
                Place::Known
            } else {
                Place::Of(seat)
            };
        }
        if up.name == NIGHTSHIFT {
            return Place::Known;
        }
    }
    Place::Loose
}

/// Whether `one`, the first agent's program below the process `top` of `seat`, is the program of that
/// seat's own agent: `top` is what Nightshift started for it, and `one` runs on the host it was
/// started on, through whatever wrapper, or is what `top` itself runs.
fn is_own_program(one: &Found<'_>, top: u32, seat: &Seat) -> bool {
    seat.launched.as_ref().is_some_and(|launched| {
        launched.pid == top && (launched.host == one.asked.host || one.row.parent == top)
    })
}

/// The processes that answer one request each. A CLI that starts itself again is one agent.
fn asking<'a>(table: &'a [Row], commands: &'a [(u32, String)]) -> Vec<Found<'a>> {
    let mut all: Vec<Found<'a>> = commands
        .iter()
        .filter_map(|(pid, line)| {
            Some(Found {
                asked: asked_agent::in_line(line)?,
                row: table.iter().find(|row| row.pid == *pid)?,
                line,
            })
        })
        .collect();
    let hosts: BTreeMap<u32, String> = all
        .iter()
        .map(|one| (one.row.pid, one.asked.host.clone()))
        .collect();
    all.retain(|one| hosts.get(&one.row.parent) != Some(&one.asked.host));
    all
}

/// The conversations of the shift that the processes `loose` name in their environment. A script
/// left in the background has no parent any more, and still says whose it is.
fn named_seats<'a>(site: &Site, loose: &[u32], seats: &'a [Seat]) -> BTreeMap<u32, &'a Seat> {
    let marks = hosts::conversation_marks();
    let mut names: Vec<&str> = marks.iter().map(String::as_str).collect();
    names.push(SHIFT_ENV);
    let told = process::variables(loose, &names);
    let shift = site.selected_shift().unwrap_or_default();
    let ours = |name: &str| {
        name == shift
            || seats
                .iter()
                .any(|seat| seat.run.selected_shift().as_deref() == Some(name))
    };
    let elsewhere = |pid: u32| {
        told.iter()
            .any(|(of, name, value)| *of == pid && name == SHIFT_ENV && !ours(value))
    };
    told.iter()
        .filter(|(pid, name, _)| name != SHIFT_ENV && !elsewhere(*pid))
        .filter_map(|(pid, _, value)| {
            let seat = seats
                .iter()
                .find(|seat| !seat.session.is_empty() && seat.session == *value)?;
            Some((*pid, seat))
        })
        .collect()
}

/// Puts the process `one` on record, or adds it to the record of the command that started it. One that is
/// on record already stays as it is.
fn note_process(
    site: &Site,
    one: &Found<'_>,
    seat: &Seat,
    known: &mut Vec<Helper>,
    items: &[Item],
    now: i64,
) -> io::Result<()> {
    let start = process::start_time(&one.row.pid.to_string());
    let is_it = |helper: &Helper| {
        helper
            .process
            .as_ref()
            .is_some_and(|(pid, was)| *pid == one.row.pid && *was == start)
    };
    if start.is_empty() || known.iter().any(is_it) {
        return Ok(());
    }
    let from = now - one.row.age.unwrap_or(0);
    let process = Some((one.row.pid, start.clone()));
    // The command that started it may be on record already.
    let asked = known.iter_mut().find(|helper| {
        helper.noticed == Noticed::Command
            && helper.process.is_none()
            && helper.host == one.asked.host
            && (helper.from - BEFORE..=helper.to.unwrap_or(now) + AFTER).contains(&from)
    });
    if let Some(helper) = asked {
        (helper.process, helper.to, helper.ended) = (process, None, None);
        return keep(site, helper);
    }
    let helper = Helper {
        key: format!("p-{}-{from}", one.row.pid),
        noticed: Noticed::Process,
        host: one.asked.host.clone(),
        model: one.asked.model.clone(),
        name: None,
        task: one.asked.asked.as_deref().and_then(task_line),
        item: seat.item.clone().or_else(|| named(one.line, items)),
        from,
        to: None,
        ended: None,
        agents: 1,
        working: None,
        tokens: None,
        usage: None,
        process,
    };
    keep(site, &helper)?;
    known.push(helper);
    Ok(())
}

/// Puts each agent whose process is seen on record, and ends the records of those that are gone.
fn look_at_processes(site: &Site) -> io::Result<()> {
    let site = &site.listing_processes_once();
    let (Some(table), Some(commands)) = (process::table(), process::commands()) else {
        return Ok(());
    };
    let found = asking(&table, &commands);
    let mut known = all(site)?;
    let open = known.iter().any(|helper| helper.to.is_none());
    if found.is_empty() && !open {
        return Ok(());
    }
    let seats = seats(site);
    let (mut mine, mut loose) = (Vec::new(), Vec::new());
    for one in &found {
        match place(&table, &found, one, &seats) {
            Place::Of(seat) => mine.push((one, seat)),
            Place::Known => {}
            Place::Loose => loose.push(one),
        }
    }
    let pids: Vec<u32> = loose.iter().map(|one| one.row.pid).collect();
    let of_env = named_seats(site, &pids, &seats);
    mine.extend(
        loose
            .into_iter()
            .filter_map(|one| Some((one, *of_env.get(&one.row.pid)?))),
    );
    let items = items(site);
    let now = epoch_now();
    for (one, seat) in mine {
        note_process(site, one, seat, &mut known, &items, now)?;
    }
    for helper in known.iter().filter(|helper| helper.to.is_none()) {
        if is_gone(site, helper) {
            close(site, &helper.key, now, Ended::Unknown, None)?;
        } else if helper.noticed == Noticed::Command
            && helper.process.is_none()
            && now - helper.from > BEGINS_WITHIN
        {
            // The command was never allowed to run, or its agent came and went.
            drop_record(site, &helper.key)?;
        }
    }
    Ok(())
}

fn drop_record(site: &Site, key: &str) -> io::Result<()> {
    folder(site).map_or(Ok(()), |folder| write::drop_path(&folder.join(key)))
}

/// Puts each subagent that no agent of the shift answers for on record, by its own transcript.
fn look_at_subagents(site: &Site) -> io::Result<()> {
    // One that ended before the shift began is no part of it.
    let Some(since) = site.path("armed").and_then(fs::written_at) else {
        return Ok(());
    };
    let known: BTreeMap<String, Helper> = all(site)?
        .into_iter()
        .filter(|helper| helper.noticed == Noticed::Subagent)
        .map(|helper| (helper.key.clone(), helper))
        .collect();
    let items = items(site);
    for seat in seats(site) {
        note_subagents(site, &seat, since, &known, &items)?;
    }
    Ok(())
}

/// Puts the subagents of the conversation of `seat` on record; `known` are those on record already.
fn note_subagents(
    site: &Site,
    seat: &Seat,
    since: i64,
    known: &BTreeMap<String, Helper>,
    items: &[Item],
) -> io::Result<()> {
    let Some(host) = recorded_host(&seat.run) else {
        return Ok(());
    };
    let Some(transcript) = turn::transcript(&seat.run, &seat.session) else {
        return Ok(());
    };
    let told = subagent_work::answered_for(site, &transcript);
    for file in usage::subagents(&transcript) {
        let written = fs::written_at(&file).unwrap_or(0);
        let Some(id) = file.file_stem() else {
            continue;
        };
        let key = format!("s-{}", plain(&id.to_string_lossy()));
        let before = known.get(&key);
        let is_settled = before
            .and_then(|helper| helper.to)
            .is_some_and(|to| written <= to);
        if told.contains_key(&file) {
            // It was seen before the shift was told whose work it does.
            if before.is_some() {
                drop_record(site, &key)?;
            }
            continue;
        }
        if written < since || is_settled {
            continue;
        }
        let read = read_subagent(site, seat, &host, &file, key, items);
        if let Some(helper) = read.filter(|helper| before != Some(helper)) {
            keep(site, &helper)?;
        }
    }
    Ok(())
}

/// The subagent whose transcript is `file`, in the conversation of `seat`.
fn read_subagent(
    site: &Site,
    seat: &Seat,
    host: &str,
    file: &Path,
    key: String,
    items: &[Item],
) -> Option<Helper> {
    let meta: serde_json::Value = record_files::text(&file.with_extension("meta.json"))
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let said = |name: &str| {
        meta[name]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let head = record_files::part(file, 0, HEAD).ok()??;
    let head = String::from_utf8_lossy(&head);
    let from = subagent::began(&head)?;
    let written = fs::written_at(file)?;
    let finished = limits::claude_subagent_finished(file);
    let silent = epoch_now() - written > crate::shift::idle::window(site) * 60;
    let is_over = finished || silent;
    // A long transcript is read whole once, when its agent is through.
    let read = is_over
        .then(|| fs::read_to_string(file).ok())
        .flatten()
        .map(|text| usage_read::claude(text.lines(), "0", ""));
    let mut cells = read.iter().flat_map(|line| line.split('\t'));
    let spent = cells
        .next()
        .map(|fields| Tokens::recorded(host, fields))
        .filter(|spent| spent.whole() > 0);
    let task = said("description");
    let model = said("model").or_else(|| cells.nth(1).map(str::to_owned));
    Some(Helper {
        key,
        noticed: Noticed::Subagent,
        host: host.to_owned(),
        model: model.filter(|model| !model.is_empty()),
        name: said("agentType"),
        item: seat
            .item
            .clone()
            .or_else(|| named(task.as_deref()?, items))
            .or_else(|| named(subagent::first_request(&head)?.as_str(), items)),
        task: task.as_deref().and_then(task_line),
        from,
        to: is_over.then(|| {
            limits::tail(file, HEAD)
                .and_then(|text| usage_scan::last(text.lines()))
                .unwrap_or(written)
                .max(written)
        }),
        ended: is_over.then_some(if finished {
            Ended::Finished
        } else {
            Ended::Unknown
        }),
        agents: 1,
        working: None,
        tokens: spent.map(Tokens::whole),
        usage: spent,
        process: None,
    })
}
