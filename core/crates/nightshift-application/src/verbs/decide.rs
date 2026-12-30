//! `ns decide`: answer one parked decision. Sets its status, who answered and when, appends the
//! note under a new `## Answer`, and for a follow-up adds one open item to the named plan, linked
//! both ways. `later` puts the question into a draft instead, and its default stays in force. The pages that list decisions are rebuilt after. With `--submission`, the first
//! answer is the answer: the same submission sent again changes nothing, and any other is told who
//! answered. An answer that comes after a live card's default shipped is recorded as a follow-up,
//! and an answer to a live card reaches the shift as a message. `wait` returns once the decision
//! is answered. `record` writes a decision the person made in a conversation, answered from the start,
//! into the project's own decisions. `dismiss` puts a notice aside, which asks nothing and takes no answer.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::attestation::{self, Did};
use crate::filing::archive;
use crate::filing::filed_shift;
use crate::host::conversations;
use crate::host::host_adapter;
use crate::host::hosts;
use crate::planning::drafts;
use crate::planning::plans::start_named;
use crate::project::paths::relative;
use crate::project::site::Site;
use crate::project::workspace::{no_records, records_folder, workspace_root};
use crate::record::decision_pages;
use crate::record::ids;
use crate::record::named_files;
use crate::record::record_files;
use crate::record::shared_text::kept;
use crate::record::trail;
use crate::rules::labels::{self, PRIORITIES, TAGS};
use crate::shift::shift_history;
use crate::shift::shift_records;
use crate::system::clock::{epoch_now, local_now, Precision};
use crate::system::lock::{PidLock, LONG_WAIT};
use crate::system::write;
use nightshift_domain::ask::{self, Card};
use nightshift_domain::attestation::{
    Role, DECISION_ANSWER, DECISION_APPROVE, DECISION_FOLLOW_UP, DECISION_IGNORE, DECISION_LATER,
    DECISION_RECORD, DECISION_REJECT, DECISION_TARGET,
};
use nightshift_domain::person::Actor;
use nightshift_domain::{decision, draft, fits, plan, punch, record};

const USAGE: &str = include_str!("../../usage/decide.txt");

fn usage_error(message: &str) -> u8 {
    eprintln!("decide: {message}");
    2
}

/// Every refusal of `ns decide` names its repair.
fn refuse(what: &str, repair: &str) -> u8 {
    super::refuse(what, Some(repair))
}

/// The project's lock, held while an answer is written.
fn hold(site: &Site) -> Result<PidLock, u8> {
    site.hold(LONG_WAIT)
        .ok_or_else(|| refuse("lock the lock is busy", "wait, then run ns decide again"))
}

/// The folder of a shift, or of the project, that holds its decisions.
const DECISIONS: &str = crate::record::decisions::DECISIONS;
/// The word that takes the place of an id, for a decision that has no record yet.
const RECORD: &str = "record";
/// The exit status of an answer that lost to an earlier one.
const ANSWERED: u8 = 3;
/// How long `wait` watches for an answer when no time is named, and how often it looks.
const WAIT_SECONDS: u64 = 540;
const WAIT_STEP: std::time::Duration = std::time::Duration::from_secs(2);

fn without_breaks(s: &str) -> String {
    s.replace(['\r', '\n'], "")
}

#[derive(Default)]
struct Call {
    project: PathBuf,
    id: String,
    answer: String,
    by: String,
    note: String,
    plan: String,
    draft: bool,
    submission: String,
    seconds: u64,
    priority: Option<String>,
    tags: Option<String>,
    title: String,
    decision: String,
    why: String,
    rejected: String,
    conversation: String,
    asked_to_choose: bool,
}

fn parse(args: &[String]) -> Result<Call, u8> {
    let mut c = Call {
        project: super::host_project(),
        seconds: WAIT_SECONDS,
        ..Call::default()
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project" | "--by" | "--note" | "--plan" | "--submission" | "--seconds"
            | "--priority" | "--tags" | "--title" | "--decision" | "--why" | "--rejected"
            | "--conversation" => {
                let Some(value) = args.get(i + 1) else {
                    return Err(usage_error(&format!("{arg} needs a value")));
                };
                match arg {
                    "--project" => c.project = value.into(),
                    "--by" => value.clone_into(&mut c.by),
                    "--note" => value.clone_into(&mut c.note),
                    "--priority" => c.priority = Some(without_breaks(value)),
                    "--tags" => c.tags = Some(without_breaks(value)),
                    "--submission" => value.clone_into(&mut c.submission),
                    "--title" => value.clone_into(&mut c.title),
                    "--decision" => value.clone_into(&mut c.decision),
                    "--why" => value.clone_into(&mut c.why),
                    "--rejected" => value.clone_into(&mut c.rejected),
                    "--conversation" => value.clone_into(&mut c.conversation),
                    "--seconds" => match value.parse() {
                        Ok(seconds) => c.seconds = seconds,
                        Err(_) => return Err(usage_error("--seconds takes whole seconds")),
                    },
                    _ => value.clone_into(&mut c.plan),
                }
                i += 2;
                continue;
            }
            "--draft" => {
                c.draft = true;
                i += 1;
                continue;
            }
            "--asked-to-choose" => {
                c.asked_to_choose = true;
                i += 1;
                continue;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(2);
            }
            a if a.starts_with("--") => return Err(usage_error(&format!("unknown argument: {a}"))),
            a if c.id.is_empty() => a.clone_into(&mut c.id),
            a if c.answer.is_empty() => a.clone_into(&mut c.answer),
            a => return Err(usage_error(&format!("unknown argument: {a}"))),
        }
        i += 1;
    }
    for field in [&mut c.id, &mut c.answer, &mut c.plan, &mut c.submission] {
        *field = without_breaks(field);
    }
    for said in [
        &mut c.note,
        &mut c.title,
        &mut c.decision,
        &mut c.why,
        &mut c.rejected,
        &mut c.conversation,
    ] {
        *said = nightshift_domain::line_ends::one_line(said);
    }
    Ok(c)
}

fn status_of(answer: &str) -> Option<&'static str> {
    match answer {
        "approve" => Some("approved"),
        "reject" => Some("rejected"),
        "ignore" => Some("ignored"),
        "answer" => Some("answered"),
        "follow-up" => Some("follow-up"),
        "later" => Some(ask::PUT_OFF),
        _ => None,
    }
}

pub fn run(args: &[String]) -> u8 {
    let c = match parse(args) {
        Ok(c) => c,
        Err(code) => return code,
    };
    if c.id.is_empty() {
        return usage_error("an id is required");
    }
    if c.id == RECORD {
        return record_made(&c).err().unwrap_or(0);
    }
    let of_record = [&c.title, &c.decision, &c.why, &c.rejected];
    if of_record.iter().any(|said| !said.is_empty()) {
        return usage_error("--title, --decision, --why and --rejected are for record");
    }
    match c.answer.as_str() {
        "wait" => wait(&c),
        "label" => label(&c),
        "dismiss" => dismiss(&c),
        _ => give(&c).err().unwrap_or(0),
    }
}

/// The answer `status` with the note given beside it, as the question for the yes says it.
fn in_words(status: &str, note: &str) -> String {
    if note.is_empty() {
        status.to_owned()
    } else {
        format!("{status}, {note}")
    }
}

/// Give the decision the answer asked for, and tell the shift that waits for it.
fn give(c: &Call) -> Result<(), u8> {
    let status = asked(c)?;
    let (site, ns, by) = answering(c)?;
    let lock = hold(&site)?;
    let file = find(&site, &ns, &c.id).ok_or_else(|| no_file(&site, &ns, &c.id))?;
    let text = to_change(&file)?;
    if let Some(code) = settled(&text, c) {
        return Err(code);
    }
    let note = kept(&site, &file, &c.note);
    let waiting = (status == ask::PUT_OFF)
        .then(|| put_off(&site, &text, &c.id))
        .flatten();
    if let Some(draft) = waiting {
        let pending = ready_sign(&site, c, &c.id, ask::PUT_OFF)?;
        return put_off_again(
            (site, &ns, &file),
            &text,
            c,
            (draft, &note),
            lock,
            pending.as_ref(),
        );
    }
    let card = Card::of(&text);
    let title = title_of(&text, &c.id);
    let finished = asks_where(&site, &ns, &file);
    // Put off, the default simply stands: there is nothing for the shift to rework.
    let late = status != ask::PUT_OFF && card.is_some_and(|card| card.default_shipped(epoch_now()));
    let placed = c.draft || !c.plan.trim().is_empty();
    check_place(c, finished, placed)?;
    let outcome = nightshift_domain::attestation::answer_outcome(status, &note);
    let pending = ready_sign(&site, c, &c.id, &outcome)?;
    let link = taken_up(c, &site, &file, &text, &note, finished)?;
    let given = Given {
        status,
        by: &by,
        note: &note,
        link: &link,
        submission: &c.submission,
        late,
    };
    answer(&file, &given).map_err(|()| {
        refuse(
            &format!("decision {} was not updated", c.id),
            &super::write_again(&site),
        )
    })?;
    drop(lock);
    finish_sign(&site, pending.as_ref())?;
    let project = site.clone();
    let pages_site = pages_site(site, &ns, &file);
    // A finished shift has nobody to send the reject to; a running or paused one still hears it.
    let reaches_shift =
        !(c.answer == "reject" && finished) && filed_home(&pages_site, &file).is_none();
    if reaches_shift && is_news(&pages_site, &text, card.is_some() || !finished, c) {
        // A shift that does not ask live went on with its default at once.
        let message = ask::answer_message(&title, &c.id, status, &c.note, late || card.is_none());
        tell_shift(&pages_site, &message);
    }
    let drafted = status == ask::PUT_OFF || (c.answer == "reject" && c.draft && finished);
    list_again(&pages_site, &file, drafted)?;
    println!("ok answer {status} {} by {by}", c.id);
    let said = in_words(status, &note);
    ask_yes(&project, pending.as_ref(), &format!("“{title}”: {said}"));
    if c.answer == "reject" && finished && !placed {
        println!(
            "ask where the correction goes: ns decide {} reject --plan <name>, or ns decide {} reject --draft",
            c.id, c.id
        );
    }
    Ok(())
}

/// Writes a decision the person made, answered by them: into the decisions of the shift in hand, or
/// the project's own with none. The same decision told again changes nothing.
fn record_made(c: &Call) -> Result<(), u8> {
    if !c.answer.is_empty() {
        return Err(usage_error(&format!("unknown argument: {}", c.answer)));
    }
    if c.title.is_empty() || c.decision.is_empty() {
        return Err(usage_error("record needs --title and --decision"));
    }
    let (site, ns, by) = answering(c)?;
    let label = |catalog, said: &Option<String>| {
        labels::named(&site, catalog, said.as_deref().unwrap_or_default(), &[])
            .map_err(|(what, repair)| refuse(&format!("label {what}"), &repair))
    };
    let priority = label(PRIORITIES, &c.priority)?;
    if priority.len() > 1 {
        return Err(usage_error("a decision has one priority"));
    }
    let tags = label(TAGS, &c.tags)?;
    let (host, session) = host_adapter::conversation_here()
        .unwrap_or_else(|| (hosts::here().unwrap_or_default(), c.conversation.clone()));
    let own = ns.join(DECISIONS);
    let in_hand = site.in_hand(&session);
    let of_shift = in_hand.as_ref().and_then(|shift| shift.path("parked"));
    let dir = of_shift.unwrap_or_else(|| own.clone());
    if dir.is_link() {
        return Err(refuse(
            &format!("decisions the folder {} is a link", dir.display()),
            "put a folder in its place, then run this again",
        ));
    }
    // Git says who gets the record, and is asked before the lock.
    let [title, said, why, rejected] = [&c.title, &c.decision, &c.why, &c.rejected]
        .map(|text| kept(&site, &dir.join("decision.md"), text));
    let unwritten = |why: &dyn std::fmt::Display| {
        refuse(
            &format!("decision it was not recorded: {why}"),
            &super::write_again(&site),
        )
    };
    let lock = hold(&site)?;
    let known = [&dir, &own]
        .into_iter()
        .find_map(|dir| made_before(dir, &title, &said));
    if let Some(id) = known {
        println!("ok record {id}");
        return Ok(());
    }
    let pending = ready_sign(&site, c, "new", &c.decision)?;
    let maker = crate::host::who::recorded(
        in_hand.as_ref().unwrap_or(&site),
        &by.person,
        c.asked_to_choose,
        &session,
    );
    let conversation = if session.is_empty() {
        session
    } else {
        conversations::remember(&site, host, &session).map_err(|e| unwritten(&e))?
    };
    // What the agent chose is its own answer: the record names the person as who asked for it.
    let by = maker.answerer().unwrap_or(by);
    let made = decision::Made {
        title: &title,
        why: &why,
        rejected: &rejected,
        conversation: &conversation,
        shift: &in_hand
            .as_ref()
            .and_then(super::super::project::site::Site::selected_shift)
            .unwrap_or_default(),
        maker,
    };
    let created = local_now(Precision::Minute);
    let text = decision::made(&made, &priority.concat(), &tags.join(", "), &created);
    let given = Given {
        status: "answered",
        by: &by,
        note: &said,
        link: "",
        submission: "",
        late: false,
    };
    let text =
        answered(&text, &given).ok_or_else(|| unwritten(&"a name or a label holds a line end"))?;
    fs::create_dir_all(&dir).map_err(|e| unwritten(&e))?;
    let file = named_files::new_file(&site, &dir, &title).map_err(|e| unwritten(&e))?;
    write::replace(&file, &text).map_err(|e| unwritten(&e))?;
    drop(lock);
    let id = id_of(&file).unwrap_or_default();
    let pending = pending.map(|(did, mut req)| {
        req.targets = vec![format!("{DECISION_TARGET}{id}")];
        (did, req)
    });
    finish_sign(&site, pending.as_ref())?;
    list_again(&pages_site(site.clone(), &ns, &file), &file, false)?;
    println!("ok record {id} {}", file.display());
    ask_yes(&site, pending.as_ref(), &format!("“{title}”: {said}"));
    Ok(())
}

/// The id of the decision in `dir` with this title and these words, when it was recorded already.
fn made_before(dir: &Path, title: &str, said: &str) -> Option<String> {
    files_in(dir).iter().find_map(|file| {
        let text = record_files::shown(file);
        let is_same = decision::title(&text) == title && decision::said_in(&text) == said;
        is_same.then(|| id_of(file)).flatten()
    })
}

/// The same answer from a second window, `later` once more: the draft is there, and there is one of
/// it. A later note is added to that draft.
fn put_off_again(
    (site, ns, file): (Site, &Path, &Path),
    text: &str,
    c: &Call,
    (draft, note): (drafts::Kept, &str),
    lock: PidLock,
    pending: Option<&(Did, attestation::ActionRequest)>,
) -> Result<(), u8> {
    if add_note_to_draft(&site, draft, note).is_err() {
        return Err(refuse(
            "draft no draft was written: the note was not added",
            &super::write_again(&site),
        ));
    }
    drop(lock);
    list_again(&pages_site(site.clone(), ns, file), file, true)?;
    finish_sign(&site, pending)?;
    let by = decision::answerer(text);
    println!("ok answer {} {} by {by}", ask::PUT_OFF, c.id);
    ask_yes(
        &site,
        pending,
        &format!("“{}”: {}", title_of(text, &c.id), ask::PUT_OFF),
    );
    Ok(())
}

/// The action a decide answer records.
fn action_of(answer: &str) -> Option<&'static str> {
    match answer {
        "approve" => Some(DECISION_APPROVE),
        "reject" => Some(DECISION_REJECT),
        "ignore" => Some(DECISION_IGNORE),
        "answer" => Some(DECISION_ANSWER),
        "follow-up" => Some(DECISION_FOLLOW_UP),
        "later" => Some(DECISION_LATER),
        RECORD => Some(DECISION_RECORD),
        _ => None,
    }
}

/// Who acts, and refuse when the rules require the person's own signature and this call has none.
fn ready_sign(
    site: &Site,
    c: &Call,
    id: &str,
    outcome: &str,
) -> Result<Option<(Did, attestation::ActionRequest)>, u8> {
    let answer = if c.id == RECORD {
        RECORD
    } else {
        c.answer.as_str()
    };
    let Some(action) = action_of(answer) else {
        return Ok(None);
    };
    let role = if matches!(answer, "approve" | RECORD) {
        Role::Approved
    } else {
        Role::Executed
    };
    let req = attestation::request(action, &format!("{DECISION_TARGET}{id}"), outcome, role);
    let did = attestation::did_in(site, &req, c.asked_to_choose, &c.conversation);
    attestation::before_verb(site, &did, action).map_err(|why| {
        refuse(
            &why,
            "click it in the app, confirm it in a terminal, or answer yes in the chat",
        )
    })?;
    Ok(Some((did, req)))
}

/// Sign the saved act. A signature that cannot be made is a warning beside it, except when the
/// rules require it.
fn finish_sign(site: &Site, pending: Option<&(Did, attestation::ActionRequest)>) -> Result<(), u8> {
    let Some((did, req)) = pending else {
        return Ok(());
    };
    match attestation::after_verb(site, did.clone(), req.clone()) {
        Ok(done) => {
            attestation::tell(&done);
            Ok(())
        }
        Err(why) => Err(refuse(
            &why,
            "the act is saved; sign it with your own key, then run ns verify",
        )),
    }
}

/// Prints the question whose yes signs the saved act as the person, once every page is written.
fn ask_yes(site: &Site, pending: Option<&(Did, attestation::ActionRequest)>, act: &str) {
    let asked = pending.and_then(|(did, req)| attestation::ask_after(site, did, req, act));
    if let Some(line) = asked {
        println!("{line}");
    }
}

/// Refuses a reject that is `placed` in a plan or a draft while its shift can still rework it.
fn check_place(c: &Call, finished: bool, placed: bool) -> Result<(), u8> {
    if c.answer == "reject" && !finished && placed {
        return Err(refuse(
            "reject its shift has not finished, so the reject goes to that shift and not to a plan or a draft",
            "answer again without --plan and --draft",
        ));
    }
    Ok(())
}

/// Whether the shift has not heard this answer: one it `waits` for, or has gone on without, and did
/// not relay itself, or one that takes the place of an answer its agents may have read.
fn is_news(site: &Site, text: &str, waits: bool, c: &Call) -> bool {
    let answered = !decision::State::of(&record::get(text, "status")).is_open();
    let armed = || site.path("armed").is_some_and(|marker| marker.holds_file());
    answered && armed() || waits && !relayed(site, c)
}

/// Writes the pages that list the decision at `file` again, or prints that they were not.
fn list_again(site: &Site, file: &Path, drafted: bool) -> Result<(), u8> {
    if listed(site, file, drafted) {
        return Ok(());
    }
    Err(refuse(
        "pages the answer is saved, but the pages that list it were not rewritten",
        "run ns pages",
    ))
}

/// Writes the pages that list the decision at `file` again, and the drafts' page when one was
/// `drafted`.
fn listed(site: &Site, file: &Path, drafted: bool) -> bool {
    let drafts = !drafted || drafts::build(site).is_ok();
    let filed = filed_home(site, file).map_or(Ok(()), |s| decision_pages::filed_page(site, &s));
    let pages = filed.and_then(|()| decision_pages::build(site));
    if let Err(why) = &pages {
        eprintln!("decide: {why}");
    }
    pages.is_ok() && drafts
}

/// Whether the shift's own conversation records an answer the owner gave it, which it has read. An
/// answer that names its submission comes from the app, wherever that was started.
fn relayed(site: &Site, c: &Call) -> bool {
    let caller = hosts::bound_session();
    c.submission.is_empty() && !caller.is_empty() && caller == shift_records::session_line(site, 1)
}

/// Sends an answer to the shift, as the owner's message.
fn tell_shift(site: &Site, message: &str) {
    use crate::shift::messages::{append, Author};
    if let Err(e) = append(site, Author::Owner, message) {
        eprintln!("decide: the answer is saved, but the shift was not sent it: {e}");
    }
}

/// The decision's title as people read it, or its id when its record has none.
fn title_of(text: &str, id: &str) -> String {
    Some(decision::shown_title(text))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| id.to_owned())
}

/// Put a notice aside: its record stays, and no list shows it as open again. A second time changes
/// nothing. A question is refused, since a dismissal would leave it without an answer.
fn dismiss(c: &Call) -> u8 {
    let (site, ns, by) = match answering(c) {
        Ok(found) => found,
        Err(code) => return code,
    };
    let held = match hold(&site) {
        Ok(held) => held,
        Err(code) => return code,
    };
    let Some(file) = find_notice(&ns, &c.id) else {
        return refuse(
            &format!("notice {}", fits::NOTICE.refusal(&c.id, open_notices(&ns))),
            "a decision is answered: approve, reject, answer, follow-up, later or ignore",
        );
    };
    let text = match to_change(&file) {
        Ok(text) => text,
        Err(code) => return code,
    };
    if decision::State::of(&record::get(&text, "status")).is_open() {
        let set = record::set(&text, "status", "ignored")
            .and_then(|text| decision::with_answerer(&text, &by))
            .and_then(|text| record::set(&text, "answered", &local_now(Precision::Minute)));
        if set.is_none_or(|text| write::replace(&file, &text).is_err()) {
            return refuse(
                &format!("notice {} was not updated", c.id),
                &super::write_again(&site),
            );
        }
    }
    drop(held);
    if !listed(&pages_site(site, &ns, &file), &file, false) {
        return refuse(
            "pages the notice is dismissed, but the pages that list it were not rewritten",
            "run ns pages",
        );
    }
    println!("ok dismiss {} by {by}", c.id);
    0
}

/// Set the decision's priority or its tags, answered or not; an empty value takes them off.
fn label(c: &Call) -> u8 {
    if c.priority.is_none() && c.tags.is_none() {
        return usage_error("label needs --priority or --tags");
    }
    let (site, ns) = match resolve(c) {
        Ok(found) => found,
        Err(code) => return code,
    };
    let held = match hold(&site) {
        Ok(held) => held,
        Err(code) => return code,
    };
    let Some(file) = find(&site, &ns, &c.id) else {
        return no_file(&site, &ns, &c.id);
    };
    let mut text = match to_change(&file) {
        Ok(text) => text,
        Err(code) => return code,
    };
    for (field, catalog, said) in [
        (decision::PRIORITY, PRIORITIES, &c.priority),
        (decision::TAGS, TAGS, &c.tags),
    ] {
        let Some(said) = said else { continue };
        let carried = decision::tags_of(&record::get(&text, field));
        let keys = match labels::named(&site, catalog, said, &carried) {
            Ok(keys) => keys,
            Err((what, repair)) => return refuse(&format!("label {what}"), &repair),
        };
        if field == decision::PRIORITY && keys.len() > 1 {
            return usage_error("a decision has one priority");
        }
        let Some(set) = record::set(&text, field, &keys.join(", ")) else {
            return refuse(
                &format!("decision {} has no header to write", c.id),
                "open its file and check the lines between the first two ---",
            );
        };
        text = set;
    }
    if write::replace(&file, &text).is_err() {
        return refuse(
            &format!("decision {} was not updated", c.id),
            &super::write_again(&site),
        );
    }
    drop(held);
    if !listed(&pages_site(site, &ns, &file), &file, false) {
        return refuse(
            "pages the labels are saved, but the decision pages were not rewritten",
            "run ns pages",
        );
    }
    println!("ok label {}", c.id);
    0
}

/// What takes the question up after an answer that leaves it for later, as the answer's own words:
/// a follow-up's plan item, the draft of one put off, or the plan or draft a reject of a finished
/// shift names. Nothing for any other answer; a plan or a draft that could not be written is refused.
fn taken_up(
    c: &Call,
    site: &Site,
    file: &Path,
    text: &str,
    note: &str,
    finished: bool,
) -> Result<String, u8> {
    match c.answer.as_str() {
        "follow-up" => follow(site, file, text, &c.id, &c.plan, note, false).map_err(|why| {
            refuse(
                &format!("plan {} did not take the item: {why}", c.plan),
                "answer again with another plan",
            )
        }),
        "later" => hold_for_later(site, file, text, &c.id, note, false).map_err(|why| {
            refuse(
                &format!("draft no draft was written: {why}"),
                &super::write_again(site),
            )
        }),
        "reject" if finished && !c.plan.trim().is_empty() => {
            follow(site, file, text, &c.id, &c.plan, note, true).map_err(|why| {
                refuse(
                    &format!("plan {} did not take the item: {why}", c.plan),
                    "answer again with another plan",
                )
            })
        }
        "reject" if finished && c.draft => hold_for_later(site, file, text, &c.id, note, true)
            .map_err(|why| {
                refuse(
                    &format!("draft no draft was written: {why}"),
                    &super::write_again(site),
                )
            }),
        _ => Ok(String::new()),
    }
}

/// The draft the decision `id` was put off into, when it still stands as put off.
fn put_off(site: &Site, text: &str, id: &str) -> Option<drafts::Kept> {
    if record::get(text, "status") != ask::PUT_OFF {
        return None;
    }
    drafts::all(site).into_iter().find(|k| {
        trail::records_in(&k.draft.from)
            .iter()
            .any(|from| from == id)
    })
}

/// The person's note, as their own words under one label. Empty when they wrote none.
fn owner_note(note: &str) -> String {
    let note = note.trim();
    if note.is_empty() {
        String::new()
    } else {
        format!("**Note:** {note}")
    }
}

/// `body` with the person's note under it, when there is one.
fn with_owner_note(mut body: String, note: &str) -> String {
    let said = owner_note(note);
    if said.is_empty() {
        return body;
    }
    if !body.is_empty() {
        body.push_str("\n\n");
    }
    body.push_str(&said);
    body
}

/// The draft a later answer or a reject makes: the question, and for a reject that the default
/// was rejected, with the person's note.
fn draft_of_answer(text: &str, note: &str, rejected: bool) -> nightshift_domain::draft::Draft {
    let mut held = draft::of_decision(text);
    if rejected {
        let default = draft::default_of(text);
        let said = if default.is_empty() {
            "The default was rejected.".to_owned()
        } else {
            format!("The default was rejected: {default}.")
        };
        if !held.body.is_empty() {
            held.body.push_str("\n\n");
        }
        held.body.push_str(&said);
    }
    held.body = with_owner_note(held.body, note);
    held
}

/// Adds the person's note to a draft that already holds this decision.
fn add_note_to_draft(site: &Site, mut kept: drafts::Kept, note: &str) -> Result<(), String> {
    let said = owner_note(note);
    if said.is_empty() || kept.draft.body.contains(&said) {
        return Ok(());
    }
    kept.draft.body = with_owner_note(kept.draft.body, note);
    kept.draft.body = drafts::told(site, &kept.draft.body);
    drafts::save(&kept)
}

/// The draft this decision already made, when one still stands.
fn draft_of(site: &Site, id: &str) -> Option<drafts::Kept> {
    drafts::all(site).into_iter().find(|k| {
        trail::records_in(&k.draft.from)
            .iter()
            .any(|from| from == id)
    })
}

/// Whether a reject of this decision asks where the correction goes: its shift is filed or ended.
/// A running or paused shift still takes the reject itself.
fn asks_where(site: &Site, ns: &Path, file: &Path) -> bool {
    if filed_home(site, file).is_some() {
        return true;
    }
    match shift_folder_of(ns, file) {
        Some(_) => shift_history::finished(&pages_site(site.clone(), ns, file)),
        None => true,
    }
}

/// The live shift whose folder holds `file`; `None` for a decision the project holds.
fn shift_folder_of(ns: &Path, file: &Path) -> Option<String> {
    [
        nightshift_domain::layout::SHIFTS_FOLDER,
        nightshift_domain::layout::LAYOUT_3_SHIFTS_FOLDER,
    ]
    .into_iter()
    .find_map(|folder| {
        file.strip_prefix(ns.join(folder))
            .ok()
            .and_then(|rest| rest.components().next())
            .map(|name| name.as_os_str().to_string_lossy().into_owned())
    })
}

/// Writes the decision's question, options and default into a draft, with its priority and tags
/// and the person's note. A reject says the default was rejected. The answer's words link the draft.
fn hold_for_later(
    site: &Site,
    file: &Path,
    text: &str,
    id: &str,
    note: &str,
    rejected: bool,
) -> Result<String, String> {
    let folder = drafts::folder(site).ok_or("this workspace keeps no drafts")?;
    let dir = |p: &Path| p.display().to_string();
    let here = file.parent().unwrap_or_else(|| Path::new(""));
    if let Some(kept) = draft_of(site, id) {
        add_note_to_draft(site, kept.clone(), note)?;
        return Ok(draft_answer_link(here, &kept, text, rejected));
    }
    let mut held = draft_of_answer(text, note, rejected);
    held.body = trail::moved(site, &held.body, here, &folder);
    held.from = format!("[{}]({})", held.title, relative(&dir(&folder), &dir(file)));
    let kept = drafts::add(site, &held)?;
    Ok(draft_answer_link(here, &kept, text, rejected))
}

/// The answer's words that link the draft, and for later that the default stays.
fn draft_answer_link(here: &Path, kept: &drafts::Kept, text: &str, rejected: bool) -> String {
    let dir = |p: &Path| p.display().to_string();
    let link = format!(
        "[{}]({})",
        kept.draft.title,
        relative(&dir(here), &dir(&kept.file))
    );
    if rejected {
        format!("Put into the draft {link}.")
    } else {
        let default = draft::default_of(text);
        let stays = if default.is_empty() {
            "What the shift did stays in force.".to_owned()
        } else {
            format!("The default stays in force: {default}.")
        };
        format!("{stays}\n\nPut off into the draft {link}.")
    }
}

/// The site whose pages show the decision at `file`: its shift's, or the project's for a decision
/// of the project inbox, which is not under a shift and would name the wrong folder.
fn pages_site(site: Site, ns: &Path, file: &Path) -> Site {
    match shift_folder_of(ns, file) {
        Some(run) => site.for_shift(&run),
        None => site,
    }
}

/// The status the call's answer gives a decision, or the usage error already printed.
fn asked(c: &Call) -> Result<&'static str, u8> {
    let Some(status) = status_of(&c.answer) else {
        return Err(usage_error(
            "the answer is approve, reject, answer, follow-up, later, ignore, wait or label, and dismiss for a notice",
        ));
    };
    if c.answer == "answer" && c.note.trim().is_empty() {
        return Err(usage_error("answer needs --note"));
    }
    if c.submission.contains(char::is_whitespace) {
        return Err(usage_error("--submission takes an id with no spaces"));
    }
    if c.answer == "follow-up" && c.plan.trim().is_empty() {
        return Err(usage_error("follow-up needs --plan"));
    }
    if c.draft && c.answer != "reject" {
        return Err(usage_error("--draft is for reject"));
    }
    if c.draft && !c.plan.trim().is_empty() {
        return Err(usage_error("reject takes --plan or --draft, not both"));
    }
    Ok(status)
}

/// How a submission to a decision that already holds one ends: acknowledged again when it is the
/// one that answered, refused with who answered when it is another. `None` for a decision still
/// open, and for an answer that names no submission, which answers again as it always has.
fn settled(text: &str, c: &Call) -> Option<u8> {
    if c.submission.is_empty() {
        return None;
    }
    let (was, who) = (record::get(text, "status"), decision::answerer(text));
    if record::get(text, ask::SUBMISSION) == c.submission {
        // The same submission again, after a lost acknowledgement: it already took effect.
        println!("ok answer {was} {} by {who}", c.id);
        return Some(0);
    }
    if decision::State::of(&was).is_open() {
        return None;
    }
    println!("refuse answered {was} by {who}");
    println!("repair the decision already has an answer; open it to read it");
    Some(ANSWERED)
}

/// The text of the decision at `file` for a change to start from, or the refusal already printed
/// when it holds something that is not text, which writing it again would lose.
fn to_change(file: &Path) -> Result<String, u8> {
    write::text_to_change(file).map_err(|e| {
        let (what, repair) = super::unreadable(file, &e);
        refuse(&what, repair)
    })
}

/// The site, its state folder and who answers, or the refusal already printed.
fn answering(c: &Call) -> Result<(Site, PathBuf, Actor), u8> {
    let (site, ns) = resolve(c)?;
    let by = super::acting(&site, &c.by)?;
    Ok((site, ns, by))
}

/// The site and its state folder, or the refusal already printed.
fn resolve(c: &Call) -> Result<(Site, PathBuf), u8> {
    let workspace = workspace_root(&c.project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        refuse(&what, &repair)
    })?;
    let ns = records_folder(&workspace);
    if !ns.holds_folder() || ns.is_link() {
        return Err(refuse(
            &format!("workspace {}", no_records(&workspace)),
            "run Setup in the project first",
        ));
    }
    let Ok(site) = Site::open(&workspace, super::named_shift()) else {
        return Err(refuse(
            &format!("workspace {}", no_records(&workspace)),
            "run Setup in the project first",
        ));
    };
    if site.path("decision-index").is_none() {
        return Err(refuse(
            "layout the workspace keeps no decision files",
            "preview the move to the current layout with ns migrate-state, make it with --apply",
        ));
    }
    Ok((site, ns))
}

/// The id `ns decide` matches: the header's, when an older file carries one, else the one at the
/// end of the file name. None for a notice, and for a file that only says where its decision went.
fn id_of(file: &Path) -> Option<String> {
    crate::record::decisions::id_of(file)
}

/// The live notice whose file name ends with `id`.
fn find_notice(ns: &Path, id: &str) -> Option<PathBuf> {
    decision_files(ns)
        .into_iter()
        .find(|f| notice_id(f).is_some_and(|(its, _)| its == id))
}

/// The id at the end of a notice's file name, with its text; none for a file that is no notice.
fn notice_id(file: &Path) -> Option<(String, String)> {
    let id = decision::file_id(&file.file_name()?.to_string_lossy())?;
    let text = record_files::shown(file);
    decision::is_notice(&text).then_some((id, text))
}

/// The notices not put aside yet, as a refusal lists them.
fn open_notices(ns: &Path) -> Vec<String> {
    decision_files(ns)
        .iter()
        .filter_map(|f| notice_id(f))
        .filter(|(_, text)| decision::State::of(&record::get(text, "status")).is_open())
        .map(|(id, text)| fits::titled(&id, &title_of(&text, &id)))
        .collect()
}

/// The Markdown files of the folder `dir`, by name.
fn files_in(dir: &Path) -> Vec<PathBuf> {
    crate::record::decisions::files_in(dir)
}

/// The decision files of live shifts and of the project.
fn decision_files(ns: &Path) -> Vec<PathBuf> {
    crate::record::decisions::decision_files(ns)
}

/// The folder of every filed shift.
fn filed_shifts(site: &Site) -> Vec<PathBuf> {
    crate::record::decisions::filed_shifts(site)
}

/// The folder of the filed shift whose decision is at `file`; `None` for a live decision.
fn filed_home(site: &Site, file: &Path) -> Option<PathBuf> {
    let root = archive::root(site)?;
    let depth = Path::new(DECISIONS).components().count() + 1;
    let shift = file.ancestors().nth(depth);
    shift
        .filter(|_| file.starts_with(&root))
        .map(Path::to_path_buf)
}

/// The file of the decision `id`: a live one, else one filed with its shift.
fn find(site: &Site, _ns: &Path, id: &str) -> Option<PathBuf> {
    crate::record::decisions::of_id(site, id)
}

/// Refuse the id that no decision file has. One that an old list of a filed shift holds as an entry
/// is named, with the way to give it a file.
fn no_file(site: &Site, ns: &Path, id: &str) -> u8 {
    entry_titled(site, id).map_or_else(
        || {
            refuse(
                &format!("decision {}", fits::DECISION.refusal(id, open(ns))),
                "give a decision's id, as the list of decisions shows it",
            )
        },
        |title| {
            refuse(
                &format!("decision \"{title}\" is an entry of an old list, with no file of its own to hold an answer"),
                "preview the files for old decisions with ns migrate-state, write them with ns migrate-state --apply, then answer again",
            )
        },
    )
}

/// The title of the decision `id` that a filed shift's list holds as an entry.
fn entry_titled(site: &Site, id: &str) -> Option<String> {
    let held = |shift: &Path, list: &Path| {
        filed_shift::listed(site, shift, list).unwrap_or_else(|e| {
            eprintln!("decide: an old list was not looked at: {e}");
            Vec::new()
        })
    };
    filed_shifts(site).iter().find_map(|shift| {
        filed_shift::lists(shift)
            .iter()
            .flat_map(|list| held(shift, list))
            .find(|entry| record::get(entry, "id") == id)
            .map(|entry| title_of(&entry, id))
    })
}

/// The live decisions that wait for an answer, as a refusal lists them.
fn open(ns: &Path) -> Vec<String> {
    decision_files(ns)
        .iter()
        .filter_map(|f| {
            let text = record_files::shown(f);
            let id = id_of(f).filter(|_| decision::standing(&text).is_open())?;
            Some(fits::titled(&id, &title_of(&text, &id)))
        })
        .collect()
}

/// One answer as it is written into a decision file.
struct Given<'a> {
    status: &'a str,
    by: &'a Actor,
    note: &'a str,
    link: &'a str,
    /// The id of the submission that carries it; empty for an answer given at the command line.
    submission: &'a str,
    /// Whether it came after a live card's default shipped.
    late: bool,
}

fn answer(file: &Path, given: &Given<'_>) -> Result<(), ()> {
    let text = fs::read_to_string(file).map_err(|_| ())?;
    let text = answered(&text, given).ok_or(())?;
    write::replace(file, &text).map_err(|_| ())
}

/// The decision file `text` with the answer `given` in its header and under it. `None` when its header
/// cannot take it.
fn answered(text: &str, given: &Given<'_>) -> Option<String> {
    let Given {
        status,
        by,
        note,
        link,
        ..
    } = *given;
    let mut text =
        record::set(text, "status", status).and_then(|text| decision::with_answerer(&text, by))?;
    let mut fields = vec![("answered", local_now(Precision::Minute))];
    if !given.submission.is_empty() {
        fields.push((ask::SUBMISSION, given.submission.to_owned()));
    }
    if given.late {
        fields.push((ask::FOLLOW_UP, "after the default was applied".to_owned()));
    }
    for (key, value) in fields {
        text = record::set(&text, key, &value)?;
    }
    if let Some(maker) = decision::after_person_answer(&text, status, &by.person) {
        text = decision::with_maker(&text, &maker)?;
    }
    let who = by.to_string();
    for part in ["\n## Answer\n\n", status, " by ", &who, "\n"] {
        text.push_str(part);
    }
    if given.late {
        text.push_str("\nThis answer came after the default was applied: a follow-up.\n");
    }
    for extra in [note, link] {
        if !extra.is_empty() {
            text.push('\n');
            text.push_str(extra);
            text.push('\n');
        }
    }
    Some(text)
}

/// One open item on the named plan, with the question and its default, the person's note, linked
/// both ways; the answer's link to the plan. A reject says the default was rejected. The caller
/// holds the lock.
fn follow(
    site: &Site,
    file: &Path,
    decision: &str,
    id: &str,
    name: &str,
    note: &str,
    rejected: bool,
) -> Result<String, String> {
    super::note_new_plan(site, name);
    let started = start_named(site, name)?;
    let plan_file = started.file();
    let text =
        crate::shift::punch_file::read(plan_file).map_err(|e| format!("it cannot be read: {e}"))?;
    let taken = punch::item_ids(&text);
    let item = ids::fresh(site, &taken).ok_or("no item id is free")?;
    let dir = |p: &Path| p.parent().map_or_default(|d| d.display().to_string());
    let href = relative(&dir(plan_file), &file.display().to_string());
    let mut asked = draft_of_answer(decision, note, rejected);
    if let (Some(from), Some(to)) = (file.parent(), plan_file.parent()) {
        asked.body = trail::moved(site, &asked.body, from, to);
    }
    let added = asked.item(&item, &[format!("Decision: [{id}]({href})")]);
    let added = kept(site, plan_file, &added);
    crate::shift::punch_file::change(plan_file, &text, &plan::insert_items(&text, &added))
        .map_err(|e| format!("it cannot be written: {e}"))?;
    let own = crate::shift::punch_file::item_file(plan_file, &item);
    let back = relative(&dir(file), &own.display().to_string());
    Ok(if own == plan_file {
        format!("[{name}]({back}#{item})")
    } else {
        format!("[{name}]({back})")
    })
}

/// `ns decide <id> wait`: return once the decision has an answer, or after `--seconds`, saying
/// which. The answer, when there is one, is printed with its note.
fn wait(c: &Call) -> u8 {
    let (site, ns) = match resolve(c) {
        Ok(found) => found,
        Err(code) => return code,
    };
    let Some(file) = find(&site, &ns, &c.id) else {
        return no_file(&site, &ns, &c.id);
    };
    let until = crate::system::clock::instant() + std::time::Duration::from_secs(c.seconds);
    loop {
        let text = record_files::shown(&file);
        let status = record::get(&text, "status");
        if !decision::State::of(&status).is_open() {
            println!(
                "ok answer {status} {} by {}",
                c.id,
                decision::answerer(&text)
            );
            let said = decision::last_answer(&record::body(&text));
            if !said.is_empty() {
                println!("{said}");
            }
            return 0;
        }
        if crate::system::clock::instant() >= until {
            println!("ok waiting {}", c.id);
            return 0;
        }
        crate::system::clock::sleep(WAIT_STEP);
    }
}
