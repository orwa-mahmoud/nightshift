//! `ns competition`: start the Builders of an item's candidates at the pace it names, show how each
//! stands, name the file a Builder writes its own account to, start the Judges, take and count their
//! votes, and record the verdict that takes one candidate. The verdict's record sits beside the item's receipt and the receipt's `## Competition`
//! section is written from it. Exit 0 done, 1 usage or an agent that did not start, 2 refused.

mod voting;

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use nightshift_domain::assignment::Assignment;
use nightshift_domain::assignment_places::Place;
use nightshift_domain::competition::{self as plan, Plan, Record, Standing, Verdict};
use nightshift_domain::competition_edit::Change;
use nightshift_domain::fits;
use nightshift_domain::judging::{listed, Strategy};
use nightshift_domain::plan_edit::{self, Edit, Refused};
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::shift_records::AgentRole;
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::competition::{self, AgentNow, AgentState, Left};
use nightshift_infra::lock::PidLock;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::{check_writable, workspace_root};
use nightshift_infra::{agents, cast, hosts, judging, plans, write};

const USAGE: &str = include_str!("../../usage/competition.txt");
const PREFIX: &str = "competition";
const LOCK_TRIES: u32 = 50;
/// What can be done with an item's competition.
const ACTIONS: [&str; 7] = ["set", "start", "show", "account", "vote", "count", "judge"];

enum Stop {
    Usage(String),
    Refuse(String, String),
}

fn usage(message: impl Into<String>) -> Stop {
    Stop::Usage(message.into())
}

fn refuse(what: impl Into<String>, repair: impl Into<String>) -> Stop {
    Stop::Refuse(what.into(), repair.into())
}

#[derive(Default)]
struct Args {
    action: String,
    project: Option<PathBuf>,
    shift: String,
    item: String,
    candidate: usize,
    with: Vec<usize>,
    by: String,
    why: String,
    recommend: bool,
    judges: bool,
    plan: String,
    /// The number of the Judge that votes, or the judges a plan's item gets.
    judge: String,
    ranking: Vec<usize>,
    examined: Option<String>,
    strategy: Option<String>,
    /// The candidates a plan's item gets, and who builds one of them, by its number.
    candidates: Option<String>,
    seats: Vec<(usize, String)>,
    /// The Judges the Coordinator goes on without, or with `start` the candidates nobody built.
    without: Vec<usize>,
}

/// The repair of an id no item has.
const BY_ID: &str = "name the item by the id on its line";

/// The refusal of a candidate the item does not have, with the ones it has.
fn no_candidate(said: usize, have: impl IntoIterator<Item = usize>) -> String {
    format!(
        "candidate {}",
        fits::CANDIDATE.refusal(&said.to_string(), have)
    )
}

fn number(text: &str, flag: &str) -> Result<usize, Stop> {
    text.parse::<usize>()
        .ok()
        .filter(|n| (1..=999).contains(n))
        .ok_or_else(|| usage(format!("{flag} counts from 1")))
}

fn numbers(text: &str, flag: &str) -> Result<Vec<usize>, Stop> {
    text.split([',', ' '])
        .filter(|p| !p.is_empty())
        .map(|p| number(p, flag))
        .collect()
}

fn parse(args: &[String]) -> Result<Args, Stop> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(usage(""));
            }
            "--recommend" => a.recommend = true,
            "--judges" => a.judges = true,
            word if !word.starts_with("--") => {
                if !a.action.is_empty() {
                    return Err(usage(format!("unknown argument: {word}")));
                }
                word.clone_into(&mut a.action);
            }
            _ => {
                let value = args
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| usage(format!("{arg} needs a value")))?;
                match arg {
                    "--project" => a.project = Some(value.into()),
                    "--shift" => a.shift = value,
                    "--item" => a.item = value,
                    "--candidates" => a.candidates = Some(value),
                    "--candidate" => match value.split_once('=') {
                        Some((n, seat)) => a.seats.push((number(n, arg)?, seat.trim().to_owned())),
                        None => a.candidate = number(&value, arg)?,
                    },
                    "--with" => a.with = numbers(&value, arg)?,
                    "--without" => a.without = numbers(&value, arg)?,
                    "--ranking" => a.ranking = numbers(&value, arg)?,
                    "--plan" => a.plan = value,
                    "--judge" => a.judge = value,
                    "--judging" => a.strategy = Some(value),
                    "--examined" => a.examined = Some(value),
                    "--by" => a.by = value,
                    "--why" => a.why = value,
                    other => return Err(usage(format!("unknown argument: {other}"))),
                }
                i += 1;
            }
        }
        i += 1;
    }
    if a.item.is_empty() {
        return Err(usage("--item is required"));
    }
    Ok(a)
}

/// The agent that calls, as its own record names it.
struct Caller {
    role: AgentRole,
    /// The shift it works for, and its item there.
    shift: String,
    item: String,
}

impl Caller {
    /// Whether it works on the item `it` is about.
    fn works_on(&self, it: &Item, id: &str) -> bool {
        self.shift == it.shift && self.item == id
    }
}

/// The item the call is about, in the shift that owns it.
struct Item {
    /// The shift's own site, also when the call comes from a Builder or a Judge.
    site: Site,
    project: PathBuf,
    shift: String,
    label: String,
    state: ItemState,
    punch: String,
    base: String,
    /// The agent that calls; `None` for the Coordinator and a person.
    caller: Option<Caller>,
    /// What a command to run next repeats, for a caller whose surroundings do not name the shift.
    reach: String,
}

impl Item {
    /// The `ns competition` command `action` on this item, as the caller can run it.
    fn command(&self, action: &str, id: &str) -> String {
        format!("ns competition {action} --item {id}{}", self.reach)
    }

    /// The command that records the choice of `candidate`, its reason left to fill in.
    fn judge_command(&self, id: &str, candidate: &str) -> String {
        format!("{} --candidate {candidate}", self.command("judge", id))
    }
}

/// The agent the call comes from: the one its surroundings name, whatever `--shift` says. A
/// subagent shares the surroundings of its session, so it is the one `--shift` names.
fn caller(own: &Site, named: &str) -> Option<Caller> {
    let recorded = |agent: &str| {
        nightshift_domain::layout::shift_name_ok(agent)
            .then(|| competition::role_of(&own.for_shift(agent)))
            .flatten()
    };
    let surroundings = super::named_shift().and_then(|agent| recorded(&agent));
    let subagent = || {
        agents::subagent(own, named)
            .is_some()
            .then(|| recorded(named))
            .flatten()
    };
    let (role, shift, item) = surroundings.or_else(subagent)?;
    Some(Caller { role, shift, item })
}

fn item(a: &Args) -> Result<Item, Stop> {
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        refuse(what, repair)
    })?;
    let named = Some(a.shift.clone()).filter(|r| !r.is_empty());
    let own = Site::choose(&workspace, named).map_err(|e| {
        refuse(
            format!("shift {e}"),
            "name a shift of this project with --shift",
        )
    })?;
    let caller = caller(&own, &a.shift);
    // A Builder and a Judge speak of their shift's item, not of a list of their own.
    let site = match competition::role_of(&own) {
        Some((_, parent, _)) => own.for_shift(&parent),
        None => own,
    };
    let shift = site.selected_shift().unwrap_or_default();
    let punch = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .ok_or_else(|| {
            refuse(
                format!("shift {shift} has no punch list"),
                "name a shift of this project with --shift",
            )
        })?;
    let found = punch::items(&punch)
        .into_iter()
        .find(|i| i.id == a.item)
        .ok_or_else(|| refuse(format!("item {}", punch::no_item(&punch, &a.item)), BY_ID))?;
    let base = nightshift_infra::receipts::base(&site, &found.label, Some(&found.id));
    let reach = if a.shift.is_empty() {
        String::new()
    } else {
        judging::reach(&workspace, &shift)
    };
    Ok(Item {
        reach,
        project: workspace,
        shift,
        label: found.label,
        state: found.state,
        punch,
        base,
        site,
        caller,
    })
}

fn planned(a: &Args, it: &Item) -> Result<Plan, Stop> {
    plan::of_label(&it.punch, &it.label).ok_or_else(|| {
        refuse(
            format!("item {} names no competition, so it is built once", a.item),
            "add a Candidates line with its seats under the item, or work it as any item",
        )
    })
}

/// The agent that builds candidate `number` where its own line leaves that open, in the words of the
/// plan's lines: as start-agent finds it.
fn default_seat(it: &Item, id: &str, number: usize) -> String {
    crate::casting::all(&it.site, None, &it.punch, None)
        .ok()
        .and_then(|(seen, _)| {
            seen.into_iter().find(|s| {
                let is_its = s.place.item.as_ref().and_then(|i| i.id.as_deref()) == Some(id);
                is_its && s.place.place == Place::Candidate(number)
            })
        })
        .map(|s| s.who.assignment().to_string())
        .filter(|words| !words.is_empty())
        .unwrap_or_else(|| nightshift_infra::shift_records::session_host(&it.site))
}

/// Who the words `spec` of a seat name in the project of `site`: a host with what it runs, a custom
/// agent, or only a character and its skills.
///
/// # Errors
/// Why the words name nobody, with the agents there are.
fn read_seat(site: &Site, spec: &str) -> Result<Assignment, String> {
    let known = |word: &str| cast::known(site, word);
    let said = Assignment::read(spec, &known, &|_| true).map_err(|e| cast::misnamed(site, &e))?;
    match &said.seat {
        Some(seat) if !hosts::known(&seat.host) && seat.host != spec.trim() => Err(format!(
            "{} is a custom agent and is named alone, with no model, effort, character or skill",
            seat.host
        )),
        _ => Ok(said),
    }
}

/// The `start-agent` arguments that name who takes the seat `said`: none for one that names only a
/// character or its skills, whose agent start-agent finds as the plan and the project say.
fn seat_args(said: &Assignment) -> Vec<String> {
    let Some(seat) = &said.seat else {
        return Vec::new();
    };
    if !hosts::known(&seat.host) {
        return vec!["--custom".to_owned(), seat.host.clone()];
    }
    let mut out = vec!["--host".to_owned(), seat.host.clone()];
    for (flag, value) in [("--model", &seat.model), ("--effort", &seat.effort)] {
        if let Some(value) = value {
            out.extend([flag.to_owned(), value.clone()]);
        }
    }
    out
}

/// Refuses words that a line of the plan cannot give a seat, such as an agent the project does not
/// have. A model its host did not list is taken, and said to be unlisted.
fn check_seat(site: &Site, spec: &str) -> Result<(), String> {
    let said = read_seat(site, spec)?;
    super::check_seats(site, [&said])
}

/// Start the Builder of candidate `number`, or Judge `number`, as `flag` says; its own verdict lines
/// are relayed under that name. `named` is the agent its own line names, empty for a candidate that
/// leaves it to the item's Builder, the plan and the project.
fn launch(it: &Item, id: &str, flag: &str, number: usize, named: &str) -> bool {
    let seat = if named.is_empty() {
        Vec::new()
    } else {
        match read_seat(&it.site, named) {
            Ok(said) => seat_args(&said),
            Err(why) => {
                println!("refuse {flag} {number} {why}");
                return false;
            }
        }
    };
    let spec = if named.is_empty() {
        default_seat(it, id, number)
    } else {
        named.to_owned()
    };
    let exe = std::env::current_exe().unwrap_or_default();
    let out = Command::new(exe)
        .args(["start-agent", "--project"])
        .arg(&it.project)
        .args(["--shift", &it.shift, "--item", id])
        .arg(format!("--{flag}"))
        .arg(number.to_string())
        .args(seat)
        .stdin(Stdio::null())
        .output();
    let (good, text) = match out {
        Ok(o) => (
            o.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        ),
        Err(e) => (false, e.to_string()),
    };
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        println!("  {flag} {number}: {line}");
    }
    if good {
        println!("ok {flag} {number} started on {spec}");
    } else {
        println!("refuse {flag} {number} did not start on {spec}");
    }
    good
}

fn count(agents: &[AgentNow], state: AgentState) -> usize {
    agents.iter().filter(|l| l.state == state).count()
}

/// What comes after the last candidate's Builder has ended, by who judges.
fn next_step(it: &Item, p: &Plan, id: &str) -> String {
    let judge = format!("{} --why \"<reason>\"", it.judge_command(id, "<n>"));
    if !p.judge.models.is_empty() {
        format!(
            "start the judges with `{} --judges`",
            it.command("start", id)
        )
    } else if p.judge.person {
        format!("the person chooses in the app; record your own recommendation with `{judge} --recommend`, park the choice, and carry on with the next item")
    } else {
        format!("compare them against the item's criteria, checks and evidence, then choose with `{judge}`")
    }
}

fn start(a: &Args, it: &Item) -> Result<u8, Stop> {
    let p = planned(a, it)?;
    if it.state != ItemState::Open {
        return Err(refuse(
            format!("item {} is not open", a.item),
            "a competition is held at an open item of a running shift",
        ));
    }
    let builders = competition::agents(&it.site, &it.shift, &a.item, false);
    if a.judges {
        return start_judges(a, it, &p, &builders);
    }
    if !a.without.is_empty() {
        voting::go_on_unbuilt(a, it, &p, &builders)?;
    }
    let mut steps = judging::Steps::of(&it.site, &a.item, &it.label);
    steps.open(
        p.strategy().unwrap_or_default(),
        p.count,
        p.judge.models.len(),
    );
    steps.write();
    let room = p
        .pace
        .at_once(p.count)
        .saturating_sub(count(&builders, AgentState::Running));
    let waiting = left(a, it).unstarted;
    let mut started = 0usize;
    let mut failed: Vec<usize> = Vec::new();
    // A Builder that cannot start takes no turn from the next one.
    for number in waiting {
        if started == room {
            break;
        }
        let named = p.seats[number - 1].trim();
        let up = launch(it, &a.item, "candidate", number, named);
        if up {
            started += 1;
        } else {
            failed.push(number);
        }
        if let Err(e) = competition::note_start(&it.site, &a.item, number, named, up) {
            eprintln!("{PREFIX}: whether candidate {number} started was not noted: {e}");
        }
    }
    let now = competition::agents(&it.site, &it.shift, &a.item, false);
    println!(
        "ok competition {} of {} candidates started now, {} running, {} ended, {} waiting their turn ({})",
        started,
        p.count,
        count(&now, AgentState::Running),
        now.len() - count(&now, AgentState::Running),
        p.count.saturating_sub(now.len()),
        p.pace.words()
    );
    say_next(a, it, &p, &failed);
    Ok(u8::from(!failed.is_empty()))
}

/// What is left to build of the item's candidates.
fn left(a: &Args, it: &Item) -> Left {
    competition::left(&it.site, &it.shift, &a.item, &it.punch)
}

/// Says what comes next, once the candidates `failed` did not start.
fn say_next(a: &Args, it: &Item, p: &Plan, failed: &[usize]) {
    let left = left(a, it);
    let again = it.command("start", &a.item);
    if left.running.is_empty() && left.unstarted.is_empty() {
        println!(
            "ok competition every candidate's Builder has ended: {}",
            next_step(it, p, &a.item)
        );
        return;
    }
    if !failed.is_empty() {
        let numbers: Vec<String> = failed.iter().map(usize::to_string).collect();
        println!(
            "repair candidate {} did not start: settle what it names and run `{again}` again, or go on with the candidates there are: `{again}{} --without {} --why \"<reason>\"`{}",
            listed(failed),
            if p.judge.models.is_empty() { "" } else { " --judges" },
            numbers.join(","),
            if left.running.is_empty() { "" } else { " once the Builders at work have ended" }
        );
    }
    if !left.running.is_empty() && left.unstarted.iter().any(|n| !failed.contains(n)) {
        println!("ok competition run `{again}` again when one has ended");
    }
}

fn start_judges(a: &Args, it: &Item, p: &Plan, builders: &[AgentNow]) -> Result<u8, Stop> {
    if p.judge.models.is_empty() {
        return Err(refuse(
            format!("judge item {} names no model as its judge ({})", a.item, p.judge.words()),
            "name the judges on the item's Judge line, or record the verdict with ns competition judge",
        ));
    }
    if !a.without.is_empty() {
        voting::go_on_unbuilt(a, it, p, builders)?;
    }
    let left = left(a, it);
    if !left.running.is_empty() || !left.unstarted.is_empty() {
        let mut what = Vec::new();
        if !left.running.is_empty() {
            what.push(format!("Builder {} is at work", listed(&left.running)));
        }
        if !left.unstarted.is_empty() {
            what.push(format!(
                "no Builder of candidate {} ever started",
                listed(&left.unstarted)
            ));
        }
        return Err(refuse(
            format!("judge not every candidate is done: {}", what.join(", and ")),
            format!("start the judges {}", voting::asking(a, it).again()),
        ));
    }
    voting::ask(a, it, p)
}

/// What the item asks for: its candidates, its judges and how the winner is found.
fn show_plan(p: Option<&Plan>) -> String {
    p.map_or_else(
        || "plan no competition: the item is built once\n".to_owned(),
        |p| {
            format!(
                "plan {} candidates, {}, judge {}\njudging {}\n",
                p.count,
                p.pace.words(),
                p.judge.words(),
                p.strategy()
                    .map_or_else(|why| why.to_string(), |s| s.words().to_owned())
            )
        },
    )
}

fn show(a: &Args, it: &Item) -> String {
    let p = plan::of_label(&it.punch, &it.label);
    let mut out = show_plan(p.as_ref());
    for (word, judges) in [("candidate", false), ("judge", true)] {
        for l in competition::agents(&it.site, &it.shift, &a.item, judges) {
            put!(out, "{word} {} {} on {}", l.number, l.state.word(), l.seat);
            if !judges {
                let account = competition::account(&it.site, &it.base, l.number);
                let (commits, dirty) = l.work(&it.site);
                put!(
                    out,
                    ", branch {}, {} commit(s){}, account {}",
                    l.branch,
                    if commits.is_empty() { "?" } else { &commits },
                    if dirty { ", uncommitted changes" } else { "" },
                    if account.is_file() {
                        account.display().to_string()
                    } else {
                        "none written".to_owned()
                    }
                );
            }
            put!(out, ", agent {}\n", l.agent);
        }
    }
    let record = competition::load(&competition::file(&it.site, &it.base));
    if p.is_some() {
        out.push_str(&voting::show(a, it, &record));
    }
    for v in &record.verdicts {
        put!(out, "verdict {} {}\n", v.standing.word(), v.sentence());
    }
    if record.verdicts.is_empty() {
        out.push_str("verdict none yet\n");
    }
    out
}

fn judge(a: &Args, it: &Item) -> Result<String, Stop> {
    if a.candidate == 0 {
        return Err(usage(
            "judge needs --candidate with the number of the one taken",
        ));
    }
    if a.why.trim().is_empty() {
        return Err(usage("judge needs --why with the reason"));
    }
    if a.with.contains(&a.candidate) {
        return Err(usage(
            "--with names the other candidates, not the one taken",
        ));
    }
    let held = lock(it)?;
    let mut record = load(a, it)?;
    for n in std::iter::once(&a.candidate).chain(&a.with) {
        if !record.candidates.iter().any(|l| l.number == *n) {
            return Err(refuse(
                no_candidate(*n, record.candidates.iter().map(|l| l.number)),
                format!(
                    "run {} for the candidates there are",
                    it.command("show", &a.item)
                ),
            ));
        }
    }
    let by = voting::speaker(a, it)?;
    let mut verdict = Verdict {
        take: a.candidate,
        with: a.with.clone(),
        by,
        standing: if a.recommend {
            Standing::Recommended
        } else {
            Standing::Chosen
        },
        at: local_now(Precision::Minute),
        why: a.why.trim().to_owned(),
    };
    let by = voting::decide(a, it, &mut record, &mut verdict)?;
    record.verdicts.push(verdict.clone());
    let section = save(it, &record)?;
    if let Some(by) = by {
        let mut steps = judging::Steps::of(&it.site, &a.item, &it.label);
        steps.verdict(&verdict, voting::decider(by));
        steps.write();
        drop(held);
        voting::tell_owner(a, it, &record, &verdict, by)?;
    }
    Ok(section)
}

fn lock(it: &Item) -> Result<PidLock, Stop> {
    it.site
        .path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
        .ok_or_else(|| {
            refuse(
                "lock the lock is busy",
                "wait, then run ns competition again",
            )
        })
}

/// The item's record, with its candidates as they stand now.
fn load(a: &Args, it: &Item) -> Result<Record, Stop> {
    let file = competition::file(&it.site, &it.base);
    let mut record = competition::load(&file);
    if let Some(why) = &record.damaged {
        return Err(refuse(
            format!("record the ballots in {} cannot be read: {why}", file.display()),
            "restore the file, or remove its line that opens with <!-- judging: and ask the Judges again",
        ));
    }
    // A candidate whose agent is gone keeps the line the record already has for it.
    for candidate in competition::snapshot(&it.site, &it.shift, &a.item, &it.base) {
        match record
            .candidates
            .iter_mut()
            .find(|l| l.number == candidate.number)
        {
            Some(kept) => *kept = candidate,
            None => record.candidates.push(candidate),
        }
    }
    record.candidates.sort_by_key(|l| l.number);
    Ok(record)
}

/// Writes the record, and the receipt's section from it; the section.
fn save(it: &Item, record: &Record) -> Result<String, Stop> {
    let unwritten = |file: &std::path::Path, e: &std::io::Error| {
        refuse(
            format!("file {} was not written: {e}", file.display()),
            check_writable(it.site.workspace()),
        )
    };
    let file = competition::file(&it.site, &it.base);
    competition::save(&file, &it.label, record).map_err(|e| unwritten(&file, &e))?;
    let section = plan::section(record, &it.base);
    let receipt = nightshift_infra::receipts::dir(&it.site).join(format!("{}.md", it.base));
    if let Ok(text) = fs::read_to_string(&receipt) {
        write::replace(&receipt, &plan::with_section(&text, &section))
            .map_err(|e| unwritten(&receipt, &e))?;
    }
    Ok(section)
}

/// The punch list that holds the item: a waiting plan's, or a shift's.
fn list_file(a: &Args) -> Result<(Site, PathBuf), Stop> {
    if a.plan.is_empty() {
        let it = item(a)?;
        if !competition::load(&competition::file(&it.site, &it.base))
            .judging
            .is_none_or(|j| j.ballots.is_empty())
        {
            return Err(refuse(
                format!("judging the Judges of item {} are voting", a.item),
                "leave it as it is until this competition is decided",
            ));
        }
        let file = it.site.path("punch-list").unwrap_or_default();
        return Ok((it.site, file));
    }
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        refuse(what, repair)
    })?;
    let site = Site::open(&workspace, None).map_err(|e| {
        refuse(
            format!("workspace {} cannot be read: {e}", workspace.display()),
            "run ns doctor in the project",
        )
    })?;
    let plan = plans::named(&site, &a.plan).map_err(|why| {
        refuse(
            format!("plan {why}"),
            "name a waiting plan with --plan, or a shift with --shift",
        )
    })?;
    let file = plan.list(&site);
    Ok((site, file))
}

/// The seats a `--judge` names, as the item's line writes them; each must be one that can start.
fn judge_words(site: &Site, words: &str) -> Result<(), Stop> {
    let line = format!("- Judge: {words}");
    let read = plan::in_body(&["- Candidates: 2", &line]);
    for spec in read.map_or_default(|p| p.judge.models) {
        check_seat(site, &spec).map_err(|why| {
            refuse(
                format!("judge {why}"),
                "name each Judge as a Builder line does, separated by ';'",
            )
        })?;
    }
    Ok(())
}

/// The candidates `a` asks for over those the item has now; `None` when it names none.
fn candidates_of(
    site: &Site,
    a: &Args,
    now: Option<&Plan>,
) -> Result<Option<plan::Candidates>, Stop> {
    if a.candidates.is_none() && a.seats.is_empty() {
        return Ok(None);
    }
    let unread = || {
        refuse(
            "candidates it asks for fewer than two",
            "write a number from 2 and a pace, such as --candidates \"3, one after the other\", or none for no competition",
        )
    };
    let mut to = match &a.candidates {
        None => now.map(Plan::candidates).ok_or_else(unread)?,
        Some(words) => {
            let mut to = plan::Candidates::parse(words).ok_or_else(unread)?;
            to.seats = now.map_or_default(|p| p.seats.clone());
            to
        }
    };
    to.seats.resize(to.count, String::new());
    for (n, seat) in &a.seats {
        let slot = to.seats.get_mut(n - 1).ok_or_else(|| {
            refuse(
                no_candidate(*n, 1..=to.count),
                "name one the item asks for, or ask for more with --candidates",
            )
        })?;
        if !seat.is_empty() {
            check_seat(site, seat).map_err(|why| {
                refuse(
                    format!("candidate {why}"),
                    "name who builds it as a Builder line does, or leave it empty for the item's own Builder",
                )
            })?;
        }
        slot.clone_from(seat);
    }
    Ok(Some(to))
}

/// Sets an item's candidates, who judges them and how the winner is found, or with none of them
/// shows them.
fn set(a: &Args) -> Result<String, Stop> {
    let strategy = a
        .strategy
        .as_deref()
        .map(Strategy::parse)
        .transpose()
        .map_err(|e| usage(e.to_string()))?;
    let judge = Some(a.judge.clone()).filter(|j| !j.trim().is_empty());
    let names_candidates = a.candidates.is_some() || !a.seats.is_empty();
    if judge.is_none() && strategy.is_none() && !names_candidates {
        return Err(usage(
            "set needs --candidates, --candidate, --judge or --judging",
        ));
    }
    if names_candidates && a.plan.is_empty() {
        return Err(usage(
            "a waiting plan's candidates are set with --plan; a shift's stay as they are",
        ));
    }
    let (site, file) = list_file(a)?;
    if let Some(words) = &judge {
        judge_words(&site, words)?;
    }
    let _held = site
        .path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
        .ok_or_else(|| {
            refuse(
                "lock the lock is busy",
                "wait, then run ns competition again",
            )
        })?;
    let unread =
        |e: std::io::Error| refuse(format!("file {}: {e}", file.display()), "check the file");
    let text = fs::read_to_string(&file).map_err(unread)?;
    let edit = if a.candidates.as_deref() == Some("none") {
        Edit::NoCompetition { id: a.item.clone() }
    } else {
        let now = asked_in(&text, &a.item);
        let mut to = Change {
            strategy,
            ..Change::default()
        };
        if let Some(candidates) = candidates_of(&site, a, now.as_ref())? {
            to = to.candidates(candidates);
        }
        if let Some(words) = &judge {
            to = to.judge(plan::judge_of(words));
        }
        Edit::Competition {
            id: a.item.clone(),
            to,
        }
    };
    let next = plan_edit::apply(&text, &edit).map_err(|e| match e {
        Refused::NoItem => refuse(format!("item {}", punch::no_item(&text, &a.item)), BY_ID),
        Refused::Invalid(why) => refuse(
            format!("judging {why}"),
            "change --judge or --judging, then run this again",
        ),
    })?;
    write::replace(&file, &next).map_err(unread)?;
    Ok(format!("ok item {}\n{}", a.item, shown_in(&next, &a.item)))
}

/// The competition the item `id` of the list `text` asks for.
fn asked_in(text: &str, id: &str) -> Option<Plan> {
    let label = punch::items(text).into_iter().find(|i| i.id == id)?.label;
    plan::of_label(text, &label)
}

/// What the item `id` of the list `text` asks for, each candidate that names its Builder included.
fn shown_in(text: &str, id: &str) -> String {
    let asked = asked_in(text, id);
    let mut out = show_plan(asked.as_ref());
    for (n, seat) in (1..).zip(asked.iter().flat_map(|p| &p.seats)) {
        if !seat.is_empty() {
            put!(out, "candidate {n} by {seat}\n");
        }
    }
    out
}

/// An item of a waiting plan, which nobody works yet.
fn show_waiting(a: &Args) -> Result<String, Stop> {
    let (_, file) = list_file(a)?;
    let text = fs::read_to_string(&file).unwrap_or_default();
    if !punch::items(&text).iter().any(|i| i.id == a.item) {
        return Err(refuse(
            format!("item {}", punch::no_item(&text, &a.item)),
            BY_ID,
        ));
    }
    Ok(shown_in(&text, &a.item))
}

fn work(a: &Args) -> Result<(String, u8), Stop> {
    match a.action.as_str() {
        "set" => return set(a).map(|text| (text, 0)),
        "show" if !a.plan.is_empty() => return show_waiting(a).map(|text| (text, 0)),
        _ => {}
    }
    let it = item(a)?;
    match a.action.as_str() {
        "start" => start(a, &it).map(|code| (String::new(), code)),
        "show" => Ok((show(a, &it), 0)),
        "account" => {
            let number = u32::try_from(a.candidate).unwrap_or(0);
            if number == 0 {
                return Err(usage("account needs --candidate with its number"));
            }
            let file = competition::account(&it.site, &it.base, number);
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir).map_err(|e| {
                    refuse(
                        format!("folder {} was not made: {e}", dir.display()),
                        check_writable(it.site.workspace()),
                    )
                })?;
            }
            Ok((format!("{}\n", file.display()), 0))
        }
        "vote" => voting::vote(a, &it).map(|text| (text, 0)),
        "count" => voting::count(a, &it).map(|text| (text, 0)),
        "judge" => judge(a, &it).map(|section| (section, 0)),
        "" => Err(usage(format!(
            "an action is required: {}",
            ACTIONS.join(", ")
        ))),
        other => Err(usage(super::no_action(other, &ACTIONS))),
    }
}

/// `ns competition set|start|show|account|vote|count|judge --item ID ...`.
pub fn run(args: &[String]) -> u8 {
    let parsed = match parse(args) {
        Ok(a) => a,
        Err(Stop::Usage(message)) => {
            if !message.is_empty() {
                eprintln!("{PREFIX}: {message}");
            }
            return 1;
        }
        Err(Stop::Refuse(what, repair)) => {
            println!("refuse {what}\nrepair {repair}");
            return 2;
        }
    };
    match work(&parsed) {
        Ok((text, code)) => {
            print!("{text}");
            code
        }
        Err(Stop::Usage(message)) => {
            eprintln!("{PREFIX}: {message}");
            1
        }
        Err(Stop::Refuse(what, repair)) => {
            println!("refuse {what}\nrepair {repair}");
            2
        }
    }
}
