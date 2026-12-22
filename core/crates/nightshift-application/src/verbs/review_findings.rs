//! `ns review finding`, `finish` and `set-aside`: what a Reviewer found in an item's work, its
//! verdict, and the Coordinator's reason for a finding it lets stand. Each is kept on the review's
//! own page and told to the timeline.

use std::path::PathBuf;

use nightshift_domain::fits;
use nightshift_domain::punch;
use nightshift_domain::review_page::{self, Verdict};
use nightshift_domain::review_step::Step;
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_infra::clock::{local_now, Precision};
use nightshift_infra::lock::PidLock;
use nightshift_infra::review_steps::{Said, Steps};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{competition, punch_file, reading, receipts, review_record};

pub(super) const FINDING: &str = "finding";
pub(super) const FINISH: &str = "finish";
pub(super) const SET_ASIDE: &str = "set-aside";
const SERIOUS: &str = "--serious";
/// How many times the site lock is tried, 0.2 seconds apart.
const LOCK_TRIES: u32 = 50;

/// Whether `args` ask for one of these actions.
pub fn is_one(args: &[String]) -> bool {
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if !arg.starts_with("--") {
            return matches!(arg.as_str(), FINDING | FINISH | SET_ASIDE);
        }
        if arg != SERIOUS {
            // A flag's value is no action.
            rest.next();
        }
    }
    false
}

#[derive(Default)]
struct Args {
    action: String,
    project: Option<PathBuf>,
    shift: String,
    item: String,
    /// Which review of the item; 0 for the caller's own, or the last.
    review: u32,
    finding: u32,
    what: String,
    why: String,
    serious: bool,
}

fn usage(message: &str) -> u8 {
    eprintln!("review: {message}");
    2
}

fn number(value: &str, flag: &str) -> Result<u32, u8> {
    value
        .parse()
        .ok()
        .filter(|n| (1..=999).contains(n))
        .ok_or_else(|| usage(&format!("{flag} counts from 1")))
}

fn parse(args: &[String]) -> Result<Args, u8> {
    let mut a = Args::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            SERIOUS => a.serious = true,
            word if !word.starts_with("--") && a.action.is_empty() => {
                word.clone_into(&mut a.action);
            }
            flag => {
                let value = rest
                    .next()
                    .cloned()
                    .ok_or_else(|| usage(&format!("{flag} needs a value")))?;
                match flag {
                    "--project" => a.project = Some(value.into()),
                    "--shift" => a.shift = value,
                    "--item" => a.item = value,
                    "--review" => a.review = number(&value, flag)?,
                    "--finding" => a.finding = number(&value, flag)?,
                    "--what" => value.trim().clone_into(&mut a.what),
                    "--why" => value.trim().clone_into(&mut a.why),
                    _ => return Err(usage(&format!("unknown argument: {flag}"))),
                }
            }
        }
    }
    let missing = match a.action.as_str() {
        _ if a.item.is_empty() => "--item is required",
        FINDING if a.what.is_empty() => "finding needs --what with the problem and where it is",
        SET_ASIDE if a.finding == 0 => "set-aside needs --finding with its number",
        SET_ASIDE if a.why.is_empty() => "set-aside needs --why with the reason",
        _ => return Ok(a),
    };
    Err(usage(missing))
}

/// One review of an item, in the shift that owns it.
struct Review {
    site: Site,
    shift: String,
    item: String,
    /// The name of the item's receipt, whose folder holds the page.
    base: String,
    number: u32,
    /// The Reviewer that made it.
    reviewer: String,
}

fn open(a: &Args) -> Result<Review, u8> {
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project).map_err(|_| {
        super::refuse(
            &format!("workspace no workspace at {}", project.display()),
            Some("run Setup in the project first"),
        )
    })?;
    let named = Some(a.shift.clone()).filter(|s| !s.is_empty());
    let own = Site::choose(&workspace, named).map_err(|e| {
        super::refuse(
            &format!("shift {e}"),
            Some("name the shift with --shift or NIGHTSHIFT_SHIFT"),
        )
    })?;
    let (site, own_number) = match competition::role_of(&own) {
        Some((AgentRole::Review(n), parent, item)) if item == a.item && a.action != SET_ASIDE => {
            (own.for_shift(&parent), Some(n))
        }
        Some(_) => {
            return Err(super::refuse(
                &format!("review {} is not this agent's to say", a.action),
                Some("a Reviewer records its own item's findings and verdict; the Coordinator sets a finding aside"),
            ))
        }
        None => (own, None),
    };
    let shift = site.selected_shift().unwrap_or_default();
    let list = punch_file::text(&site);
    let found = punch::items(&list)
        .into_iter()
        .find(|i| i.id == a.item)
        .ok_or_else(|| {
            super::refuse(
                &format!("item {}", punch::no_item(&list, &a.item)),
                Some("name the item by the id on its line"),
            )
        })?;
    let base = receipts::base(&site, &found.label, Some(&found.id));
    let reviews = reading::reviews(&site, &shift, &a.item);
    let held = |n: &u32| review_record::file(&site, &base, *n).is_file();
    let none = |said: &str| {
        let made = reviews.iter().filter(|n| held(n));
        super::refuse(
            &format!("review {}", fits::REVIEW.refusal(said, made)),
            Some(&format!(
                "start one with `ns start-agent --item {} --review --shift {shift}`",
                a.item
            )),
        )
    };
    let asked = Some(a.review).filter(|n| *n > 0);
    let number = own_number
        .or(asked)
        .or_else(|| reviews.last().copied())
        .ok_or_else(|| none(""))?;
    if !held(&number) {
        return Err(none(&number.to_string()));
    }
    Ok(Review {
        reviewer: agent_name(&shift, AgentRole::Review(number), &a.item),
        item: a.item.clone(),
        site,
        shift,
        base,
        number,
    })
}

impl Review {
    fn steps(&self) -> Steps<'_> {
        Steps {
            site: &self.site,
            item: &self.item,
        }
    }

    fn tell(&self, step: Step, serious: Option<bool>) {
        self.steps().tell(
            step,
            Said {
                by: &self.reviewer,
                round: Some(self.number),
                serious,
                ..Said::default()
            },
        );
    }

    /// Change the page of review `number`; `None` when there was nothing to change.
    fn edit<T>(
        &self,
        number: u32,
        change: impl FnOnce(&str) -> Option<(String, T)>,
    ) -> Result<Option<T>, u8> {
        review_record::edit(&self.site, &self.base, number, change).map_err(|e| {
            let page = review_record::file(&self.site, &self.base, number);
            super::refuse(
                &format!("review {} was not written: {e}", page.display()),
                Some(&super::write_again(&self.site)),
            )
        })
    }

    fn finding(&self, a: &Args) -> Result<(), u8> {
        let number = self
            .edit(self.number, |text| {
                Some(review_page::add(text, a.serious, &a.what))
            })?
            .unwrap_or_default();
        self.tell(Step::Findings, Some(a.serious));
        println!(
            "ok finding {number} of review {} is recorded; give the verdict with ns review finish --item {} when all is read",
            self.number, self.item
        );
        Ok(())
    }

    /// Settle the findings of earlier reviews whose work this one read changed. Answers the ones
    /// that stay open, because nothing changed since.
    fn settle_earlier(&self) -> Result<Vec<String>, u8> {
        let read = |n| reading::of_review(&self.site, &self.shift, &self.item, n);
        let now = read(self.number);
        let mut left = Vec::new();
        for earlier in
            (1..self.number).filter(|n| review_record::file(&self.site, &self.base, *n).is_file())
        {
            let page = review_record::page(&self.site, &self.base, earlier);
            let fixed = !reading::same_work(&read(earlier), &now);
            for f in page.open() {
                if !fixed {
                    left.push(format!("{} of review {earlier}", f.number));
                    continue;
                }
                let why = format!("fixed, as review {} read it", self.number);
                self.edit(earlier, |text| {
                    Some((review_page::settle(text, f.number, &why)?, ()))
                })?;
            }
        }
        Ok(left)
    }

    fn finish(&self) -> Result<(), u8> {
        let page = review_record::page(&self.site, &self.base, self.number);
        if !page.unread.is_empty() {
            let file = review_record::file(&self.site, &self.base, self.number);
            for line in &page.unread {
                super::refuse(
                    &format!("finding a line of the page cannot be read as one: {line:?}"),
                    Some(&format!(
                        "record it with `ns review finding --item {} --what \"<the problem and where>\"`, or leave it out of {} when it is none; anything else goes above {}; then run this again",
                        self.item,
                        file.display(),
                        review_page::FINDINGS
                    )),
                );
            }
            return Err(1);
        }
        let open = page.open().count();
        let verdict = if open == 0 {
            Verdict::Approved
        } else {
            Verdict::ChangesRequested
        };
        let left = self.settle_earlier()?;
        let at = local_now(Precision::Minute);
        let said = self.edit(self.number, |text| {
            (page.verdict != Some(verdict)).then(|| (review_page::decide(text, verdict, &at), ()))
        })?;
        if said.is_some() {
            let step = match verdict {
                Verdict::Approved => Step::Approved,
                Verdict::ChangesRequested => Step::ChangesRequested,
            };
            self.tell(step, None);
        }
        let findings = match open {
            0 => String::new(),
            n => format!(", {n} open finding(s)"),
        };
        println!("ok review {}: {}{findings}", self.number, verdict.words());
        if !left.is_empty() {
            println!(
                "warn finding {} is still open: the work is as it was when it was found",
                left.join(", ")
            );
        }
        Ok(())
    }

    fn set_aside(&self, a: &Args) -> Result<(), u8> {
        let done = self.edit(self.number, |text| {
            let why = format!("set aside by the Coordinator: {}", a.why);
            Some((review_page::settle(text, a.finding, &why)?, ()))
        })?;
        if done.is_some() {
            println!(
                "ok finding {} of review {} is set aside",
                a.finding, self.number
            );
            return Ok(());
        }
        let page = review_record::page(&self.site, &self.base, self.number);
        if page.findings.iter().any(|f| f.number == a.finding) {
            println!(
                "ok already done - finding {} of review {} is settled",
                a.finding, self.number
            );
            return Ok(());
        }
        Err(super::refuse(
            &format!(
                "finding {}",
                fits::REVIEW_FINDING.refusal(
                    &a.finding.to_string(),
                    page.findings
                        .iter()
                        .map(|f| fits::titled(&f.number.to_string(), &f.what))
                )
            ),
            Some(&format!(
                "read the page {}",
                review_record::file(&self.site, &self.base, self.number).display()
            )),
        ))
    }
}

fn work(a: &Args) -> Result<(), u8> {
    let review = open(a)?;
    let _held = review
        .site
        .path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
        .ok_or_else(|| {
            super::refuse(
                "lock another change to the records holds the site lock",
                Some("run this again in a moment"),
            )
        })?;
    match a.action.as_str() {
        FINDING => review.finding(a),
        FINISH => review.finish(),
        _ => review.set_aside(a),
    }
}

/// `ns review finding|finish|set-aside`.
pub fn run(args: &[String]) -> u8 {
    match parse(args).and_then(|a| work(&a)) {
        Ok(()) => 0,
        Err(code) => code,
    }
}
