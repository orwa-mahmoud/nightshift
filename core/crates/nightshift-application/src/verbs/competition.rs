//! `ns competition`: start the Builders of an item's candidates at the pace it names, show how each
//! stands, name the file a Builder writes its own account to, and record the verdict that takes one
//! candidate. The verdict's record sits beside the item's receipt and the receipt's `## Competition`
//! section is written from it. Exit 0 done, 1 usage or an agent that did not start, 2 refused.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use nightshift_domain::competition::{self as plan, Plan, Standing, Verdict};
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::worker_seats::{self, Seat};
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::competition::{self, AgentNow, AgentState};
use nightshift_infra::lock::PidLock;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{hosts, worker, write};

const USAGE: &str = include_str!("../../usage/competition.txt");
const PREFIX: &str = "competition";
const LOCK_TRIES: u32 = 50;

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
                let number = |what: &str| {
                    value
                        .parse::<usize>()
                        .ok()
                        .filter(|n| (1..=999).contains(n))
                        .ok_or_else(|| usage(format!("{what} counts from 1")))
                };
                match arg {
                    "--project" => a.project = Some(value.into()),
                    "--shift" => a.shift = value,
                    "--item" => a.item = value,
                    "--candidate" => a.candidate = number("--candidate")?,
                    "--with" => {
                        a.with = value
                            .split([',', ' '])
                            .filter(|p| !p.is_empty())
                            .map(|p| {
                                p.parse::<usize>()
                                    .ok()
                                    .filter(|n| (1..=999).contains(n))
                                    .ok_or_else(|| usage("--with takes candidate numbers, from 1"))
                            })
                            .collect::<Result<_, _>>()?;
                    }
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
}

fn item(a: &Args) -> Result<Item, Stop> {
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project).map_err(|_| {
        refuse(
            format!("workspace no workspace at {}", project.display()),
            "run Setup in the project first",
        )
    })?;
    let named = Some(a.shift.clone()).filter(|r| !r.is_empty());
    let own = Site::choose(&workspace, named).map_err(|e| {
        refuse(
            format!("shift {e}"),
            "name a shift of this project with --shift",
        )
    })?;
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
        .ok_or_else(|| {
            refuse(
                format!("item no item {} in shift {shift}", a.item),
                "name the item by the id on its line",
            )
        })?;
    let base = nightshift_infra::receipts::base(&site, &found.label, Some(&found.id));
    Ok(Item {
        project: workspace,
        shift,
        label: found.label,
        state: found.state,
        punch,
        base,
        site,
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

/// The seat that builds a candidate the item leaves open: the item's own Builder, else the one the
/// rules name, else the host the shift itself runs on.
fn default_seat(it: &Item, id: &str) -> String {
    let own = worker_seats::read(&it.punch, id).map_or_default(|[worker, _, _]| worker);
    if !own.trim().is_empty() {
        return own;
    }
    let rule = |field: &str| {
        nightshift_infra::prefs::pref(
            &it.site,
            nightshift_domain::rules::AGENTS_BLOCK,
            &format!("{}.{field}", nightshift_domain::run_records::BUILDER),
        )
    };
    let clean = |v: String| Some(v).filter(|v| !matches!(v.as_str(), "" | "null"));
    match clean(rule("host")) {
        Some(host) => worker_seats::render(&Seat::Host {
            host,
            model: clean(rule("model")).unwrap_or_default(),
            effort: clean(rule("effort")).unwrap_or_default(),
        }),
        None => nightshift_infra::shift_records::session_host(&it.site),
    }
}

/// The `start-agent` arguments that name who takes a seat.
fn seat_args(spec: &str) -> Option<Vec<String>> {
    let any = |_: &str| true;
    match worker_seats::parse(spec, &|h| hosts::known(h), &any) {
        Some(Seat::Host {
            host,
            model,
            effort,
        }) => {
            let mut out = vec!["--host".to_owned(), host];
            for (flag, v) in [("--model", model), ("--effort", effort)] {
                if !v.is_empty() {
                    out.extend([flag.to_owned(), v]);
                }
            }
            Some(out)
        }
        Some(Seat::None) => None,
        None => worker::custom_name_ok(spec.trim())
            .then(|| vec!["--custom".to_owned(), spec.trim().to_owned()]),
    }
}

/// Start the Builder of candidate `number`, or Judge `number`, as `flag` says; its own verdict lines
/// are relayed under that name.
fn launch(it: &Item, id: &str, flag: &str, number: usize, spec: &str) -> bool {
    let Some(seat) = seat_args(spec) else {
        println!(
            "refuse {flag} {number} names no host or custom worker this project knows: {spec}"
        );
        return false;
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

fn all_ended(p: &Plan, builders: &[AgentNow]) -> bool {
    builders.len() >= p.count && builders.iter().all(|l| l.state != AgentState::Running)
}

/// What comes after the last candidate's Builder has ended, by who judges.
fn next_step(p: &Plan, id: &str) -> String {
    let judge = format!("ns competition judge --item {id} --candidate <n> --why \"<reason>\"");
    if !p.judge.models.is_empty() {
        format!("start the judges with `ns competition start --item {id} --judges`, then record the verdict that stands with `{judge}`")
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
    let room = p
        .pace
        .at_once(p.count)
        .saturating_sub(count(&builders, AgentState::Running));
    let waiting: Vec<usize> = (1..=p.count)
        .filter(|n| !builders.iter().any(|l| l.number as usize == *n))
        .collect();
    let fallback = default_seat(it, &a.item);
    let (mut started, mut failed) = (0usize, 0usize);
    for number in waiting.iter().take(room) {
        let named = p.seats[number - 1].trim();
        let spec = if named.is_empty() {
            fallback.as_str()
        } else {
            named
        };
        if launch(it, &a.item, "candidate", *number, spec) {
            started += 1;
        } else {
            failed += 1;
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
    if all_ended(&p, &now) {
        println!(
            "ok competition every candidate's Builder has ended: {}",
            next_step(&p, &a.item)
        );
    } else if p.count > now.len() {
        println!(
            "ok competition run `ns competition start --item {}` again when one has ended",
            a.item
        );
    }
    Ok(u8::from(failed > 0))
}

fn start_judges(a: &Args, it: &Item, p: &Plan, builders: &[AgentNow]) -> Result<u8, Stop> {
    if p.judge.models.is_empty() {
        return Err(refuse(
            format!("judge item {} names no model as its judge ({})", a.item, p.judge.words()),
            "name the judges on the item's Judge line, or record the verdict with ns competition judge",
        ));
    }
    if !all_ended(p, builders) {
        return Err(refuse(
            "judge the candidates' Builders have not all ended",
            format!(
                "run ns competition show --item {} and start the judges once they have",
                a.item
            ),
        ));
    }
    let judges = competition::agents(&it.site, &it.shift, &a.item, true);
    let mut failed = 0usize;
    for (n, spec) in p.judge.models.iter().enumerate() {
        let number = n + 1;
        if judges.iter().any(|j| j.number as usize == number) {
            continue;
        }
        if !launch(it, &a.item, "judge", number, spec) {
            failed += 1;
        }
    }
    println!(
        "ok judges each records its verdict with ns competition judge --recommend; then record the one that stands"
    );
    Ok(u8::from(failed > 0))
}

fn show(a: &Args, it: &Item) -> String {
    let mut out = String::new();
    match plan::of_label(&it.punch, &it.label) {
        Some(p) => put!(
            out,
            "plan {} candidates, {}, judge {}\n",
            p.count,
            p.pace.words(),
            p.judge.words()
        ),
        None => out.push_str("plan no competition: the item is built once\n"),
    }
    for (word, judges) in [("candidate", false), ("judge", true)] {
        for l in competition::agents(&it.site, &it.shift, &a.item, judges) {
            put!(out, "{word} {} {} on {}", l.number, l.state.word(), l.seat);
            if !judges {
                let account = competition::account(&it.site, &it.base, l.number);
                put!(
                    out,
                    ", branch {}, {} commit(s){}, account {}",
                    l.branch,
                    if l.commits.is_empty() {
                        "?"
                    } else {
                        &l.commits
                    },
                    if l.dirty { ", uncommitted changes" } else { "" },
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
    let _lock = it
        .site
        .path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
        .ok_or_else(|| {
            refuse(
                "lock the lock is busy",
                "wait, then run ns competition again",
            )
        })?;
    let file = competition::file(&it.site, &it.base);
    let mut record = competition::load(&file);
    let now = competition::snapshot(&it.site, &it.shift, &a.item, &it.base);
    // A candidate whose agent is gone keeps the line the record already has for it.
    for candidate in now {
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
    for n in std::iter::once(&a.candidate).chain(&a.with) {
        if !record.candidates.iter().any(|l| l.number == *n) {
            return Err(refuse(
                format!("candidate item {} has no candidate {n}", a.item),
                format!(
                    "run ns competition show --item {} for the candidates there are",
                    a.item
                ),
            ));
        }
    }
    let by = if a.by.trim().is_empty() {
        "the coordinator".to_owned()
    } else {
        a.by.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    record.verdicts.push(Verdict {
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
    });
    competition::save(&file, &it.label, &record).map_err(|e| {
        refuse(
            format!("file {} was not written: {e}", file.display()),
            "check that .nightshift/ is writable",
        )
    })?;
    let section = plan::section(&record, &it.base);
    let receipt = nightshift_infra::receipts::dir(&it.site).join(format!("{}.md", it.base));
    if let Ok(text) = fs::read_to_string(&receipt) {
        write::replace(&receipt, &plan::with_section(&text, &section)).map_err(|e| {
            refuse(
                format!("file {} was not written: {e}", receipt.display()),
                "check that .nightshift/ is writable",
            )
        })?;
    }
    Ok(section)
}

fn work(a: &Args) -> Result<(String, u8), Stop> {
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
                        "check that .nightshift/ is writable",
                    )
                })?;
            }
            Ok((format!("{}\n", file.display()), 0))
        }
        "judge" => judge(a, &it).map(|section| (section, 0)),
        "" => Err(usage(
            "an action is required: start, show, account or judge",
        )),
        other => Err(usage(format!("unknown action: {other}"))),
    }
}

/// `ns competition start|show|account|judge --item ID ...`.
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
