//! `ns attempts`: start an item's several attempts as helper runs at the pace it names, show how
//! each stands, name the file an attempt writes its own account to, and record the verdict that
//! takes one of them. The verdict's record sits beside the item's receipt and the receipt's
//! `## Attempts` section is written from it. Exit 0 done, 1 usage or a lane that did not start,
//! 2 refused.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use nightshift_domain::attempts::{self as plan, Plan, Standing, Verdict};
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::worker_seats::{self, Seat};
use nightshift_infra::attempts::{self, LaneNow, LaneState};
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::lock::PidLock;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{hosts, worker, write};

const USAGE: &str = include_str!("../../usage/attempts.txt");
const PREFIX: &str = "attempts";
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
    run: String,
    item: String,
    lane: u32,
    take: usize,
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
                    "--run" => a.run = value,
                    "--item" => a.item = value,
                    "--lane" => a.lane = u32::try_from(number("--lane")?).unwrap_or(0),
                    "--take" => a.take = number("--take")?,
                    "--with" => {
                        a.with = value
                            .split([',', ' '])
                            .filter(|p| !p.is_empty())
                            .map(|p| {
                                p.parse::<usize>()
                                    .ok()
                                    .filter(|n| (1..=999).contains(n))
                                    .ok_or_else(|| usage("--with takes attempt numbers, from 1"))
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
    /// The shift's own site: the parent's, when the call comes from an attempt or a judge.
    site: Site,
    project: PathBuf,
    run: String,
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
    let named = Some(a.run.clone()).filter(|r| !r.is_empty());
    let own = Site::choose(&workspace, named)
        .map_err(|e| refuse(format!("run {e}"), "name a run of this project with --run"))?;
    // An attempt and a judge speak of their shift's item, not of a list of their own.
    let site = match attempts::role_of(&own) {
        Some((_, parent, _)) => own.for_shift(&parent),
        None => own,
    };
    let run = site.selected_shift().unwrap_or_default();
    let punch = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .ok_or_else(|| {
            refuse(
                format!("run {run} has no punch list"),
                "name a run of this project with --run",
            )
        })?;
    let found = punch::items(&punch)
        .into_iter()
        .find(|i| i.id == a.item)
        .ok_or_else(|| {
            refuse(
                format!("item no item {} in run {run}", a.item),
                "name the item by the id on its line",
            )
        })?;
    let base = nightshift_infra::receipts::base(&site, &found.label, Some(&found.id));
    Ok(Item {
        project: workspace,
        run,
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
            format!(
                "item {} is not set for several attempts, so it is worked once",
                a.item
            ),
            "add an Attempts line with its lanes under the item, or work it as any item",
        )
    })
}

/// The seat that works a lane the item leaves open: the item's own worker, else the helper the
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

/// The `start-helper` arguments that name who works a lane.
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
            .then(|| vec!["--worker".to_owned(), spec.trim().to_owned()]),
    }
}

/// Start one lane as a helper run; its own verdict lines are relayed under the lane.
fn launch(it: &Item, id: &str, flag: &str, lane: usize, spec: &str) -> bool {
    let Some(seat) = seat_args(spec) else {
        println!("refuse {flag} {lane} names no host or custom worker this project knows: {spec}");
        return false;
    };
    let exe = std::env::current_exe().unwrap_or_default();
    let out = Command::new(exe)
        .args(["start-helper", "--project"])
        .arg(&it.project)
        .args(["--run", &it.run, "--item", id])
        .arg(format!("--{flag}"))
        .arg(lane.to_string())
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
        println!("  {flag} {lane}: {line}");
    }
    if good {
        println!("ok {flag} {lane} started on {spec}");
    } else {
        println!("refuse {flag} {lane} did not start on {spec}");
    }
    good
}

fn count(lanes: &[LaneNow], state: LaneState) -> usize {
    lanes.iter().filter(|l| l.state == state).count()
}

fn all_ended(p: &Plan, lanes: &[LaneNow]) -> bool {
    lanes.len() >= p.count && lanes.iter().all(|l| l.state != LaneState::Running)
}

/// What comes after the last attempt has ended, by who judges.
fn next_step(p: &Plan, id: &str) -> String {
    let judge = format!("ns attempts judge --item {id} --take <n> --why \"<reason>\"");
    if !p.judge.models.is_empty() {
        format!("start the judges with `ns attempts start --item {id} --judges`, then record the verdict that stands with `{judge}`")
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
            "attempts are made at an open item of a running shift",
        ));
    }
    let lanes = attempts::lanes(&it.site, &it.run, &a.item, false);
    if a.judges {
        return start_judges(a, it, &p, &lanes);
    }
    let room = p
        .pace
        .at_once(p.count)
        .saturating_sub(count(&lanes, LaneState::Running));
    let waiting: Vec<usize> = (1..=p.count)
        .filter(|n| !lanes.iter().any(|l| l.number as usize == *n))
        .collect();
    let fallback = default_seat(it, &a.item);
    let (mut started, mut failed) = (0usize, 0usize);
    for lane in waiting.iter().take(room) {
        let named = p.lanes[lane - 1].trim();
        let spec = if named.is_empty() {
            fallback.as_str()
        } else {
            named
        };
        if launch(it, &a.item, "attempt", *lane, spec) {
            started += 1;
        } else {
            failed += 1;
        }
    }
    let now = attempts::lanes(&it.site, &it.run, &a.item, false);
    println!(
        "ok attempts {} of {} started now, {} running, {} ended, {} waiting their turn ({})",
        started,
        p.count,
        count(&now, LaneState::Running),
        now.len() - count(&now, LaneState::Running),
        p.count.saturating_sub(now.len()),
        p.pace.words()
    );
    if all_ended(&p, &now) {
        println!(
            "ok attempts every attempt has ended: {}",
            next_step(&p, &a.item)
        );
    } else if p.count > now.len() {
        println!(
            "ok attempts run `ns attempts start --item {}` again when one has ended",
            a.item
        );
    }
    Ok(u8::from(failed > 0))
}

fn start_judges(a: &Args, it: &Item, p: &Plan, lanes: &[LaneNow]) -> Result<u8, Stop> {
    if p.judge.models.is_empty() {
        return Err(refuse(
            format!("judge item {} names no model as its judge ({})", a.item, p.judge.words()),
            "name the judges on the item's Judge line, or record the verdict with ns attempts judge",
        ));
    }
    if !all_ended(p, lanes) {
        return Err(refuse(
            "judge the attempts have not all ended",
            format!(
                "run ns attempts show --item {} and start the judges once they have",
                a.item
            ),
        ));
    }
    let judges = attempts::lanes(&it.site, &it.run, &a.item, true);
    let mut failed = 0usize;
    for (n, spec) in p.judge.models.iter().enumerate() {
        let lane = n + 1;
        if judges.iter().any(|j| j.number as usize == lane) {
            continue;
        }
        if !launch(it, &a.item, "judge", lane, spec) {
            failed += 1;
        }
    }
    println!(
        "ok judges each records its verdict with ns attempts judge --recommend; then record the one that stands"
    );
    Ok(u8::from(failed > 0))
}

fn show(a: &Args, it: &Item) -> String {
    let mut out = String::new();
    match plan::of_label(&it.punch, &it.label) {
        Some(p) => put!(
            out,
            "plan {} attempts, {}, judge {}\n",
            p.count,
            p.pace.words(),
            p.judge.words()
        ),
        None => out.push_str("plan one attempt: the item is worked once\n"),
    }
    for (word, judges) in [("attempt", false), ("judge", true)] {
        for l in attempts::lanes(&it.site, &it.run, &a.item, judges) {
            put!(out, "{word} {} {} on {}", l.number, l.state.word(), l.seat);
            if !judges {
                let account = attempts::account(&it.site, &it.base, l.number);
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
            put!(out, ", run {}\n", l.run);
        }
    }
    let record = attempts::load(&attempts::file(&it.site, &it.base));
    for v in &record.verdicts {
        put!(out, "verdict {} {}\n", v.standing.word(), v.sentence());
    }
    if record.verdicts.is_empty() {
        out.push_str("verdict none yet\n");
    }
    out
}

fn judge(a: &Args, it: &Item) -> Result<String, Stop> {
    if a.take == 0 {
        return Err(usage("judge needs --take with the attempt's number"));
    }
    if a.why.trim().is_empty() {
        return Err(usage("judge needs --why with the reason"));
    }
    if a.with.contains(&a.take) {
        return Err(usage("--with names the other attempts, not the one taken"));
    }
    let _lock = it
        .site
        .path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
        .ok_or_else(|| refuse("lock the lock is busy", "wait, then run ns attempts again"))?;
    let file = attempts::file(&it.site, &it.base);
    let mut record = attempts::load(&file);
    let now = attempts::snapshot(&it.site, &it.run, &a.item, &it.base);
    // A lane whose run is gone keeps the line the record already has for it.
    for lane in now {
        match record.lanes.iter_mut().find(|l| l.number == lane.number) {
            Some(kept) => *kept = lane,
            None => record.lanes.push(lane),
        }
    }
    record.lanes.sort_by_key(|l| l.number);
    for n in std::iter::once(&a.take).chain(&a.with) {
        if !record.lanes.iter().any(|l| l.number == *n) {
            return Err(refuse(
                format!("attempt item {} has no attempt {n}", a.item),
                format!(
                    "run ns attempts show --item {} for the attempts made",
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
        take: a.take,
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
    attempts::save(&file, &it.label, &record).map_err(|e| {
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
            if a.lane == 0 {
                return Err(usage("account needs --lane with the attempt's number"));
            }
            let file = attempts::account(&it.site, &it.base, a.lane);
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

/// `ns attempts start|show|account|judge --item ID ...`.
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
