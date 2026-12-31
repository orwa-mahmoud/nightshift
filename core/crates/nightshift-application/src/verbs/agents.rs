//! `ns agents`: who does the work, on a project and on one item.
//!
//! With no role and no item it prints the three project defaults; `--role` with `--host`,
//! `--model` or `--effort` sets one default in the rules file, refused while a shift is armed;
//! `--item` with `--plan` or `--shift` prints that item's Builder, Review and Fallback lines, and
//! with `--builder`, `--review` or `--fallback` sets them. `--plan` without an item prints who works
//! that plan's shift and who works every item that names nobody, and sets them the same way. Exit 0
//! done, 1 usage or not written, 2 refused.

use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::crew::cast::{self, CONNECTION_FIELD};
use crate::host::hosts::{known, worker_name_ok};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::{no_records, records_folder, workspace_root};
use crate::rules::rule_change;
use crate::system::lock::{PidLock, SHORT_WAIT};
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::assignment::{Assignment, Unreadable};
use nightshift_domain::assignment_places::Place;
use nightshift_domain::line_ends::one_line;
use nightshift_domain::plan_edit::{self, Edit, Refused};
use nightshift_domain::review_limits::Limits;
use nightshift_domain::reviewers::Agreement;
use nightshift_domain::team::{Builders, Change, Misworded};
use nightshift_domain::worker_seats::{self, Role};
use nightshift_domain::{plan_records, punch};
use serde_json::{Map, Value};

const ROLES: [&str; 3] = [
    "coordinator",
    nightshift_domain::shift_records::BUILDER,
    "reviewer",
];

const USAGE: &str = include_str!("../../usage/agents.txt");

/// A refusal: its exit status, what failed, and what to do.
struct Die(u8, String, Option<&'static str>);

fn die(code: u8, message: impl Into<String>) -> Die {
    Die(code, message.into(), None)
}

#[derive(Default)]
struct Args {
    project: Option<PathBuf>,
    role: String,
    host: Option<String>,
    connection: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    plan: String,
    shift: String,
    item: String,
    seats: Vec<(Role, String)>,
    /// The plan's own `Main` and `Builders` lines.
    coordinator: Option<String>,
    builders: Option<String>,
}

impl Args {
    fn item_flags(&self) -> bool {
        !self.plan.is_empty() || !self.shift.is_empty() || !self.seats.is_empty()
    }

    fn shift_flags(&self) -> bool {
        self.coordinator.is_some() || self.builders.is_some()
    }
}

fn parse(args: &[String]) -> Result<Args, Die> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if matches!(flag, "-h" | "--help") {
            print!("{USAGE}");
            return Err(Die(1, String::new(), None));
        }
        let valued = [
            "--project",
            "--role",
            "--host",
            "--connection",
            "--model",
            "--effort",
            "--plan",
            "--shift",
            "--item",
            "--builder",
            "--review",
            "--reviewing",
            "--review-rounds",
            "--review-message",
            "--fallback",
            "--coordinator",
            "--builders",
        ];
        if !valued.contains(&flag) {
            return Err(die(1, format!("unknown argument: {flag}")));
        }
        let value = args
            .get(i + 1)
            .cloned()
            .ok_or_else(|| die(1, format!("{flag} needs a value")))?;
        match flag {
            "--project" => a.project = Some(PathBuf::from(value)),
            "--role" => a.role = value,
            "--host" => a.host = Some(value),
            "--connection" => a.connection = Some(value),
            "--model" => a.model = Some(value),
            "--effort" => a.effort = Some(value),
            "--plan" => a.plan = value,
            "--shift" => a.shift = value,
            "--item" => a.item = value,
            "--builder" => a.seats.push((Role::Builder, value)),
            "--review" => a.seats.push((Role::Review, value)),
            "--reviewing" => a.seats.push((Role::Reviewing, value)),
            "--review-rounds" => a.seats.push((Role::ReviewRounds, value)),
            "--review-message" => a.seats.push((Role::ReviewMessage, value)),
            "--coordinator" => a.coordinator = Some(value),
            "--builders" => a.builders = Some(value),
            _ => a.seats.push((Role::Fallback, value)),
        }
        i += 2;
    }
    Ok(a)
}

/// `ns agents [--project DIR] ...`.
pub fn run(args: &[String]) -> u8 {
    match parse(args).and_then(|a| dispatch(&a)) {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(Die(code, message, hint)) => {
            if !message.is_empty() {
                eprintln!("agents: {message}");
            }
            if let Some(hint) = hint {
                eprintln!("agents: {hint}");
            }
            code
        }
    }
}

/// Refuses flags that name two jobs at once, or an item without the plan or shift that holds it.
fn check_flags(a: &Args) -> Result<(), Die> {
    if !a.role.is_empty() && !a.item.is_empty() {
        return Err(die(1, "pass a role or an item, not both"));
    }
    if !a.role.is_empty() && (a.item_flags() || a.shift_flags()) {
        return Err(die(1, "a role and an item take different flags"));
    }
    if a.shift_flags() && (a.plan.is_empty() || !a.item.is_empty()) {
        return Err(die(
            1,
            "--coordinator and --builders are a plan's: pass --plan, and no item",
        ));
    }
    if a.item.is_empty() && a.item_flags() && (a.plan.is_empty() || !a.shift.is_empty()) {
        return Err(die(1, "pass --item with --plan or --shift"));
    }
    Ok(())
}

fn dispatch(a: &Args) -> Result<String, Die> {
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project).map_err(|e| die(1, e.to_string()))?;
    let ns = records_folder(&workspace);
    if !ns.holds_folder() || ns.is_link() {
        return Err(die(
            1,
            format!("{} — run Setup first", no_records(&workspace)),
        ));
    }
    check_flags(a)?;
    let site = Site::open(&workspace, super::named_shift())
        .map_err(|e| die(1, format!("the layout table cannot be read: {e}")))?;
    if !a.role.is_empty() {
        return set_role(&site, a);
    }
    let site = of_named(&site, a)?;
    if !a.item.is_empty() {
        return item(&site, a);
    }
    if !a.plan.is_empty() {
        return plan(&site, a);
    }
    print_roles(&site)
}

/// The site whose rules name the agents: a waiting plan's, a named shift's, else the project's.
fn of_named(site: &Site, a: &Args) -> Result<Site, Die> {
    if !a.plan.is_empty() {
        let waiting = crate::planning::plans::named(site, &a.plan).map_err(|why| die(2, why))?;
        return Ok(site.for_waiting(&waiting.key, &waiting.dir));
    }
    if !a.shift.is_empty() {
        site.known_shift(&a.shift).map_err(|why| die(2, why))?;
        return Ok(site.for_shift(&a.shift));
    }
    Ok(site.clone())
}

fn rules_file(site: &Site) -> Result<PathBuf, Die> {
    let rules = site
        .path("rules")
        .ok_or_else(|| die(1, "this layout names no rules file"))?;
    if !is_plain_file(&rules) {
        return Err(die(1, "no rules.json — run Setup first"));
    }
    Ok(rules)
}

fn read_rules(rules: &Path) -> Result<Map<String, Value>, Die> {
    rule_change::document(rules).map_err(|_| die(1, "could not read rules.json"))
}

fn field<'a>(role: Option<&'a Value>, key: &str) -> &'a str {
    role.and_then(|r| r.get(key))
        .and_then(Value::as_str)
        .unwrap_or("")
}

/// What `role` is set to, in one line; the connection only when one is named.
fn role_words(role: &str, seat: &Seat) -> String {
    let said = |part: &Option<String>| part.clone().unwrap_or_default();
    format!(
        "role {role} host {} model {} effort {}",
        seat.place(),
        said(&seat.model),
        said(&seat.effort)
    )
}

fn print_roles(site: &Site) -> Result<String, Die> {
    let doc = read_rules(&rules_file(site)?)?;
    let agents = doc.get(nightshift_domain::rules::AGENTS_BLOCK);
    let mut out = String::new();
    for name in ROLES {
        let role = agents.and_then(|w| w.get(name));
        let seat = Seat::of_parts(|key| field(role, key).to_owned());
        writeln!(out, "{}", role_words(name, &seat)).expect("a String takes any text");
    }
    Ok(out)
}

fn site_lock(site: &Site) -> Result<PidLock, Die> {
    site.hold(SHORT_WAIT).ok_or(Die(
        1,
        "the lock is busy".into(),
        Some("wait, then run ns agents again"),
    ))
}

fn set_role(site: &Site, a: &Args) -> Result<String, Die> {
    if !ROLES.contains(&a.role.as_str()) {
        return Err(die(1, "--role is coordinator, builder or reviewer"));
    }
    if [&a.host, &a.connection, &a.model, &a.effort]
        .iter()
        .all(|part| part.is_none())
    {
        return Err(die(1, "name a host, connection, model or effort"));
    }
    let rules = rules_file(site)?;
    let _held = site_lock(site)?;
    // A shift keeps its agents; a named shift does not narrow that.
    if Site::open(site.workspace(), None).is_ok_and(|s| s.is_live()) {
        return Err(Die(
            2,
            "a shift is on; who does the work stays as it is until the shift stops".into(),
            Some("stop the shift with ns stop-shift, then set the default again"),
        ));
    }
    let mut doc = read_rules(&rules)?;
    let role = role_entry(&mut doc, &a.role)?;
    let before = choices(role);
    set_choices(site, role, a)?;
    let set = choices(role);
    check_choices(&set, set != before)?;
    let next = nightshift_domain::json::pretty(&Value::Object(doc)) + "\n";
    if let Err(e) = nightshift_domain::rules::scan(&next) {
        return Err(die(1, format!("rules.json would not load: {e}")));
    }
    crate::system::write::replace(&rules, &next)
        .map_err(|_| die(1, "could not write rules.json"))?;
    Ok(format!("ok {}\n", role_words(&a.role, &set)))
}

/// The rules' entry for `role` under `agents`, made empty when it is not there yet.
fn role_entry<'a>(
    doc: &'a mut Map<String, Value>,
    role: &str,
) -> Result<&'a mut Map<String, Value>, Die> {
    let agents = doc
        .entry(nightshift_domain::rules::AGENTS_BLOCK)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| die(1, "could not read rules.json"))?;
    let entry = agents.entry(role.to_owned()).or_insert(Value::Null);
    if entry.is_null() {
        *entry = serde_json::json!({"effort": "", "fallback": [], "host": "", "model": ""});
    }
    entry
        .as_object_mut()
        .ok_or_else(|| die(1, "could not update rules.json"))
}

/// Refuses a model and an effort that do not go with the host beside them. What the role has already
/// stays, unless it is `new`.
fn check_choices(seat: &Seat, new: bool) -> Result<(), Die> {
    let said = |part: &Option<String>| part.clone().unwrap_or_default();
    let (host, model, effort) = (&seat.host, &said(&seat.model), &said(&seat.effort));
    if !effort.is_empty() && model.is_empty() {
        return Err(Die(
            2,
            "an effort needs a model".into(),
            Some("set a model, or clear the effort"),
        ));
    }
    if !new {
        return Ok(());
    }
    if let Some(why) = cast::takes_no_model(host, model, effort) {
        return Err(Die(2, why, Some("clear them: add --model '' --effort ''")));
    }
    if let Some(id) = &seat.connection {
        crate::app::agents::has_connection(host, id).map_err(|why| die(2, why))?;
    }
    super::check_model(host, model, effort).map_err(|why| die(2, why))
}

/// The agent the role has; its host is empty when it says none.
fn choices(role: &Map<String, Value>) -> Seat {
    Seat::of_parts(|key| {
        let said = role.get(key).and_then(Value::as_str);
        said.unwrap_or_default().to_owned()
    })
}

/// Sets the host, connection, model and effort `a` names on the role; an empty one clears it, and
/// another host starts on its own default connection. An agent that
/// cannot take the role, or a name no host accepts, is refused; the agent it has already stays.
fn set_choices(site: &Site, role: &mut Map<String, Value>, a: &Args) -> Result<(), Die> {
    if let Some(host) = &a.host {
        let has = choices(role).host;
        if *host != has {
            role.remove(CONNECTION_FIELD);
        }
        if !host.is_empty() && *host != has {
            if let Some(why) = cast::cannot_be(site, &a.role, host) {
                return Err(die(2, why));
            }
        }
        role.insert("host".into(), Value::String(host.clone()));
    }
    match a.connection.as_deref() {
        Some("") => {
            role.remove(CONNECTION_FIELD);
        }
        Some(id) => {
            role.insert(CONNECTION_FIELD.into(), id.into());
        }
        None => {}
    }
    for (key, value) in [("model", &a.model), ("effort", &a.effort)] {
        let Some(value) = value else {
            continue;
        };
        if !value.is_empty() && !worker_name_ok(value) {
            return Err(die(
                2,
                format!("{key} {value} is not a name a host accepts"),
            ));
        }
        role.insert(key.into(), Value::String(value.clone()));
    }
    Ok(())
}

/// The file that holds the item: the named plan, or the named shift's punch list.
fn item_file(site: &Site, a: &Args) -> Result<PathBuf, Die> {
    if !a.plan.is_empty() && !a.shift.is_empty() {
        return Err(die(1, "pass --plan or --shift, not both"));
    }
    if !a.plan.is_empty() {
        if crate::planning::plans::root(site).is_none() {
            return Err(die(2, "this project keeps its plans in an older layout; preview the move with ns migrate-state, then make it with --apply"));
        }
        return crate::planning::plans::named(site, &a.plan)
            .map(|plan| plan.list(site))
            .map_err(|why| die(2, why));
    }
    if a.shift.is_empty() {
        return Err(die(1, "pass --plan or --shift with --item"));
    }
    if !site.keeps_shifts() {
        return Err(die(2, "--shift needs a workspace that keeps named shifts"));
    }
    site.known_shift(&a.shift).map_err(|why| die(2, why))?;
    let file = site
        .for_shift(&a.shift)
        .path("punch-list")
        .filter(|f| is_plain_file(f));
    file.ok_or_else(|| die(2, format!("no punch list for {}", a.shift)))
}

fn item(site: &Site, a: &Args) -> Result<String, Die> {
    let file = item_file(site, a)?;
    if a.item.is_empty()
        || !a
            .item
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return Err(die(1, "the id is letters and digits"));
    }
    let read = || {
        crate::shift::punch_file::read(&file)
            .map_err(|e| die(1, format!("could not read {}: {e}", file.display())))
    };
    let no_item = |text: &str| die(2, punch::no_item(text, &a.item));
    let text = read()?;
    let specs = worker_seats::read(&text, &a.item);
    if a.seats.is_empty() {
        return specs
            .map(|s| worker_seats::report(&s))
            .ok_or_else(|| no_item(&text));
    }
    let there = on_lines(site, &specs.unwrap_or_default());
    let set = a
        .seats
        .iter()
        .map(|(role, spec)| {
            let words = canon(site, &there, *role, spec)?;
            Ok((*role, (!words.is_empty()).then(|| role.line(&words))))
        })
        .collect::<Result<Vec<_>, Die>>()?;
    let _held = site_lock(site)?;
    let text = read()?;
    let next = worker_seats::rewrite(&text, &a.item, &set).ok_or_else(|| no_item(&text))?;
    crate::shift::punch_file::change(&file, &text, &next)
        .map_err(|_| die(1, "could not write the item"))?;
    let specs = worker_seats::read(&next, &a.item).ok_or_else(|| no_item(&next))?;
    Ok(format!(
        "ok item {}\n{}",
        a.item,
        worker_seats::report(&specs)
    ))
}

fn refusal(who: &str, why: &str, hint: Option<&'static str>) -> Die {
    Die(2, format!("{who}: {why}"), hint)
}

/// Each agent that a role's spec names, or why it cannot be read.
fn named_in(site: &Site, role: Role, spec: &str) -> Vec<Result<Assignment, Unreadable>> {
    let known = |name: &str| cast::known(site, name);
    let name_ok = |n: &str| worker_name_ok(n);
    match role {
        Role::Fallback => worker_seats::fallbacks(spec, &known, &name_ok),
        Role::Review => worker_seats::reviewers(spec, &known, &name_ok),
        Role::Reviewing | Role::ReviewRounds | Role::ReviewMessage => Vec::new(),
        Role::Builder => vec![Assignment::read(spec, &known, &name_ok)],
    }
}

/// The agents that the lines `specs` name.
fn on_lines(site: &Site, specs: &worker_seats::Specs) -> Vec<Assignment> {
    Role::ALL
        .into_iter()
        .flat_map(|role| named_in(site, role, &specs[role as usize]))
        .filter_map(Result::ok)
        .collect()
}

/// The agents that the plan `text` names, for its shift and for every item that names nobody.
fn on_plan(site: &Site, text: &str) -> Vec<Assignment> {
    let team = nightshift_domain::team::Team::of(text);
    let mut there = on_lines(site, &plan_records::contract_lines(text));
    there.extend(team.coordinator);
    there.extend(
        team.builders
            .into_iter()
            .flat_map(|builders| builders.seats)
            .map(|(_, seat)| seat),
    );
    there
}

/// Refuses what an agent `said` names cannot be given, with the ones that fit. One that is `there`
/// already stays, whether or not it still fits.
fn check_seats<'a>(
    site: &Site,
    there: &[Assignment],
    said: impl IntoIterator<Item = &'a Assignment>,
) -> Result<(), Die> {
    let new = said.into_iter().filter(|one| !there.contains(one));
    super::check_seats(site, new).map_err(|why| die(2, why))
}

/// A role's spec in its written form, over the agents that are `there`; empty when it takes the
/// line off.
fn canon(site: &Site, there: &[Assignment], role: Role, spec: &str) -> Result<String, Die> {
    if spec.is_empty() {
        return Ok(String::new());
    }
    let known = |name: &str| cast::known(site, name);
    let name_ok = |n: &str| worker_name_ok(n);
    let read = named_in(site, role, spec);
    let (canon, otherwise, hint) = match role {
        Role::Builder => (
            worker_seats::canon_builder(spec, &known, &name_ok),
            "it is a host, with an optional model and effort",
            Some("for example: cursor model grok effort xhigh"),
        ),
        Role::Review => (
            worker_seats::canon_review(spec, &known, &name_ok),
            "it is none, or one or more hosts, separated by ';'",
            Some("for example: codex; claude model opus"),
        ),
        Role::Reviewing => {
            return Agreement::parse(spec)
                .map(|way| way.words().to_owned())
                .map_err(|e| refusal(role.word(), &e.to_string(), None));
        }
        Role::ReviewRounds => {
            return Limits::parse(spec)
                .map(|limits| limits.to_string())
                .map_err(|e| refusal(role.word(), &e.to_string(), None));
        }
        // A plan's line holds it, so it is written as one.
        Role::ReviewMessage => return Ok(one_line(spec)),
        Role::Fallback => (
            worker_seats::canon_fallback(spec, &known, &name_ok),
            "it is one or more hosts, separated by ';'",
            Some("for example: cursor model a; claude"),
        ),
    };
    let Some(canon) = canon else {
        let misread = read.into_iter().find_map(Result::err);
        let why = misread.map_or_else(|| otherwise.to_owned(), |e| cast::misnamed(site, &e));
        return Err(refusal(role.word(), &why, hint));
    };
    check_seats(site, there, read.iter().flatten())?;
    Ok(canon)
}

/// What the flags ask of the plan's `Main` and `Builders` lines, over the agents that are `there`.
fn shift_change(site: &Site, there: &[Assignment], a: &Args) -> Result<Change, Die> {
    let main = match a.coordinator.as_deref() {
        None => None,
        Some("") => Some(None),
        Some(spec) => {
            let known = |name: &str| known(name);
            let said = Assignment::read(spec, &known, &|n| worker_name_ok(n)).map_err(|e| {
                let role = cast::rules_role(Place::Coordinator);
                let why = match &e {
                    Unreadable::UnknownAgent(name) => cast::cannot_be(site, role, name),
                    _ => None,
                };
                refusal(role, &why.unwrap_or_else(|| e.to_string()), None)
            })?;
            check_seats(site, there, [&said])?;
            Some(Some(said))
        }
    };
    let builders = match a.builders.as_deref() {
        None => None,
        Some("") => Some(None),
        Some(words) => {
            let known = |name: &str| cast::known(site, name);
            let read = Builders::strict(words, &known, &|n| worker_name_ok(n)).map_err(|e| {
                let why = match &e {
                    Misworded::Entry(misread) => cast::misnamed(site, misread),
                    Misworded::Form => e.to_string(),
                };
                refusal(
                    "builders",
                    &why,
                    Some("for example: at most 3 at once: 2 × claude model opus; 1 × codex"),
                )
            })?;
            check_seats(site, there, read.seats.iter().map(|(_, said)| said))?;
            Some(Some(read))
        }
    };
    Ok(Change {
        main,
        builders,
        ..Change::default()
    })
}

/// The lines of the plan `text` that say who works its shift, then who works every item that names
/// nobody.
fn plan_report(text: &str) -> String {
    let team = nightshift_domain::team::Team::of(text);
    let words = |said: Option<String>| said.unwrap_or_default();
    format!(
        "coordinator {}\nbuilders {}\n{}",
        words(team.coordinator.map(|c| c.to_string())),
        words(team.builders.map(|b| b.to_string())),
        worker_seats::report(&plan_records::contract_lines(text))
    )
}

/// Who works a plan's shift and every item that names nobody, read or set on the plan itself.
fn plan(site: &Site, a: &Args) -> Result<String, Die> {
    let file = item_file(site, a)?;
    let unread = |_| die(1, "could not read the plan");
    let text = crate::shift::punch_file::read(&file).map_err(unread)?;
    if a.seats.is_empty() && !a.shift_flags() {
        return Ok(plan_report(&text));
    }
    let there = on_plan(site, &text);
    let set = a
        .seats
        .iter()
        .map(|(role, spec)| Ok((*role, canon(site, &there, *role, spec)?)))
        .collect::<Result<Vec<_>, Die>>()?;
    let change = shift_change(site, &there, a)?;
    let _held = site_lock(site)?;
    let before = crate::shift::punch_file::read(&file).map_err(unread)?;
    let mut text = before.clone();
    let refused = |why: Refused| match why {
        Refused::NoItem => die(2, "the plan has no such item"),
        Refused::Invalid(why) => die(2, why),
    };
    if a.shift_flags() {
        text = plan_edit::apply(&text, &change.edit()).map_err(refused)?;
    }
    if !set.is_empty() {
        text = plan_edit::apply(&text, &Edit::Roles { set }).map_err(refused)?;
    }
    crate::shift::punch_file::change(&file, &before, &text)
        .map_err(|e| die(1, format!("could not write the plan: {e}")))?;
    Ok(format!("ok plan {}\n{}", a.plan, plan_report(&text)))
}
