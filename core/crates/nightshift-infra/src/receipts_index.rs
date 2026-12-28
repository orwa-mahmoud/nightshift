//! The receipts index of a live receipts folder, and of a filed one: the head, the timeline,
//! the rows and totals, the database diagrams, and each receipt's navigation line.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDateTime, TimeZone};

use nightshift_domain::database;
use nightshift_domain::list_files::{CONTRACT_FILE, ONE_FILE_LIST};
use nightshift_domain::receipt_cells::{time_cell, Cells};
use nightshift_domain::receipts_index::{self as index, Interval, Row};
use nightshift_domain::timeline::{timeline, Colours};

use crate::receipt_files::{cell, private_evidence, rewrite_keeping_time};
use crate::receipt_ledger::{refresh, session_data, usage_cells};
use crate::record_files;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::write;

/// The shift's drawn timeline, beside its receipts index.
pub const TIMELINE_FILE: &str = "timeline.svg";

/// The model colours the timeline uses.
const COLOURS: &str = include_str!("../../../../plugins/nightshift/lib/model-colours.tsv");
/// The file an item that changes a database fills in its receipt's folder.
pub const DATABASE_FACTS: &str = "database.md";
/// The picture Nightshift draws from those facts, for an item and for the shift.
pub const DATABASE_PICTURE: &str = "database.svg";
/// The picture an agent drew itself because it explains the change better. Nightshift shows it in
/// place of its own and never writes it.
const OWN_DATABASE_PICTURE: &str = "database-picture.svg";

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// The shift's day: the punch list's `Date:`, else the policy's creation in local time, else the
/// local day it armed, else today.
#[must_use]
pub fn shift_date(site: &Site) -> String {
    shift_date_of(
        site.path("punch-list").as_deref(),
        site.path("shift-policy").as_deref(),
        crate::usage::dir(site).as_deref(),
    )
}

/// As [`shift_date`], from a shift's punch list, policy and usage folder wherever they are kept.
#[must_use]
pub fn shift_date_of(punch: Option<&Path>, policy: Option<&Path>, usage: Option<&Path>) -> String {
    if let Some(text) = punch.and_then(|p| crate::punch_file::read(p).ok()) {
        if let Some(day) = text.lines().find_map(|l| l.strip_prefix("Date:")) {
            let day = day.trim_start_matches([' ', '\t']);
            let day = day.split(['\r', '\n']).next().unwrap_or("");
            if !day.is_empty() {
                return day.to_owned();
            }
        }
    }
    let created = policy
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| {
            let at = t.find("\"createdAt\"")?;
            let rest = t[at + 11..]
                .trim_start_matches([' ', '\t'])
                .strip_prefix(':')?
                .trim_start_matches([' ', '\t'])
                .strip_prefix('"')?;
            Some(rest[..rest.find('"')?].to_owned())
        });
    if let Some(day) = created
        .and_then(|s| NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%SZ").ok())
        .and_then(|t| crate::clock::local_day(t.and_utc().timestamp()))
    {
        return day;
    }
    let armed = usage
        .and_then(|d| fs::read_to_string(d.join(nightshift_domain::layout::MARKS_FILE)).ok())
        .and_then(|m| {
            m.lines().find_map(|l| {
                let mut c = l.split('\t');
                let at = c.next()?;
                (c.next() == Some("arm")
                    && !at.is_empty()
                    && at.bytes().all(|b| b.is_ascii_digit()))
                .then(|| at.parse().ok())?
            })
        });
    armed
        .and_then(crate::clock::local_day)
        .unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string())
}

/// The shift summaries filed in a receipts folder, in byte order.
#[must_use]
pub fn morning_names(dir: &Path) -> Vec<String> {
    if !is_plain_folder(dir) {
        return Vec::new();
    }
    let mut out: Vec<String> = fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .filter(|e| is_plain_file(&e.path()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| {
                n.starts_with("morning-")
                    && Path::new(n).extension().is_some_and(|e| e == "md")
                    && !n.ends_with(".original.md")
            })
            .collect()
    });
    out.sort_by_cached_key(|name| {
        let page = record_files::shown(&dir.join(name));
        let ended = page
            .lines()
            .find_map(|l| l.strip_prefix("- Ended: "))
            .map(str::to_owned);
        // An earlier page says no end; its name opens with its day.
        let day = name.strip_prefix("morning-").unwrap_or(name).to_owned();
        (ended.unwrap_or(day), name.clone())
    });
    out
}

/// The shift whose receipts a folder holds, or empty for a workspace that keeps one shift.
#[must_use]
pub fn owner_shift(dir: &Path) -> String {
    let parent = dir.parent();
    let shaped = dir.file_name().is_some_and(|n| n == "receipts")
        && parent
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .is_some_and(|n| n == nightshift_domain::layout::SHIFTS_FOLDER);
    if shaped {
        parent
            .and_then(Path::file_name)
            .map_or_default(|n| n.to_string_lossy().into_owned())
    } else {
        String::new()
    }
}

fn first_line(path: &Path) -> String {
    let text = record_files::shown(path);
    let line = text.split('\n').next().unwrap_or("");
    let line = line.strip_suffix('\r').unwrap_or(line);
    line.strip_prefix("# ").unwrap_or(line).to_owned()
}

/// The number of a receipt's item: the one its file is named by, else the one its heading starts
/// with, else the heading itself.
fn item_of(receipt: &Path) -> String {
    let leading = |text: &str| {
        let digits = text.chars().take_while(char::is_ascii_digit).count();
        text[..digits].trim_start_matches('0').to_owned()
    };
    let title = first_line(receipt);
    let named = receipt
        .file_stem()
        .map_or_default(|n| leading(&n.to_string_lossy()));
    [named, leading(&title)]
        .into_iter()
        .find(|n| !n.is_empty())
        .unwrap_or(title)
}

/// Draw the database pictures of a filed shift's receipts folder again, from the facts it keeps.
/// Nothing else in the folder is touched.
pub fn redraw_filed(dir: &Path) {
    let receipts: Vec<PathBuf> = filed_receipts(dir).into_iter().map(|(_, r)| r).collect();
    database_draw(dir, &receipts);
}

/// Whether the picture an agent drew of the whole shift is newer than every item's facts.
fn own_picture_is_current(dir: &Path, nav: &[PathBuf]) -> bool {
    let changed = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).ok();
    let own = dir.join(OWN_DATABASE_PICTURE);
    is_plain_file(&own)
        && nav
            .iter()
            .filter_map(|receipt| changed(&receipt.with_extension("").join(DATABASE_FACTS)))
            .all(|facts| changed(&own).is_some_and(|drawn| drawn >= facts))
}

/// Draw each item's `database.svg` from its `database.md`, and the shift's from every item's.
fn database_draw(dir: &Path, nav: &[PathBuf]) {
    let mut all: Vec<database::Fact> = Vec::new();
    let mut any = false;
    for receipt in nav.iter().filter(|p| is_plain_file(p)) {
        let base = receipt.with_extension("");
        let facts = base.join(DATABASE_FACTS);
        if !is_plain_file(&facts) {
            continue;
        }
        any = true;
        let rows = database::rows(&item_of(receipt), &record_files::shown(&facts));
        all.extend(rows.iter().cloned());
        put_svg(
            &base.join(DATABASE_PICTURE),
            database::diagram(&rows, false),
        );
    }
    if any {
        put_svg(&dir.join(DATABASE_PICTURE), database::diagram(&all, true));
    }
}

/// Remove a page or chart that no longer applies. One already gone is fine; any other failure
/// is reported, since the stale file stays behind.
fn remove_stale(path: &Path) {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            eprintln!("ns: could not remove {}: {e}", path.display());
        }
        _ => {}
    }
}

fn put_svg(path: &Path, svg: Option<String>) {
    let written = match svg {
        // One already drawn so is left alone, so a redraw never looks like a change.
        Some(text) if fs::read_to_string(path).is_ok_and(|drawn| drawn == text) => Ok(()),
        Some(text) => write::replace(path, &text),
        None => Err(io::Error::other("nothing to draw")),
    };
    if written.is_err() {
        // A diagram with nothing left to draw, or one that cannot be written, is not left stale.
        remove_stale(path);
    }
}

/// The line of a receipt that tells of a database change; `None` for one that tells of none.
fn database_line(receipt: &Path) -> Option<String> {
    let tells = is_plain_file(receipt)
        && record_files::shown(receipt)
            .lines()
            .any(|l| l.strip_suffix('\r').unwrap_or(l) == "## Database changes");
    if !tells {
        return None;
    }
    let name = receipt
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let mark = if receipt.with_extension("").join(DATABASE_FACTS).is_file() {
        String::new()
    } else {
        format!(" — no `{DATABASE_FACTS}`, so no diagram")
    };
    let title = first_line(receipt);
    Some(format!("- [{title}](./{name}){mark}\n"))
}

fn database_lines(dir: &Path, nav: &[PathBuf]) -> String {
    database_draw(dir, nav);
    let svg = is_plain_file(&dir.join(DATABASE_PICTURE));
    let listed: String = nav.iter().filter_map(|p| database_line(p)).collect();
    if !svg && listed.is_empty() {
        return String::new();
    }
    let mut out = "\n## Database changes\n\n".to_owned();
    if svg {
        let drawn = format!("(./{DATABASE_PICTURE})\n\n");
        if own_picture_is_current(dir, nav) {
            for part in [
                "![Database changes](./",
                OWN_DATABASE_PICTURE,
                ")\n\n[Every table and column]",
                &drawn,
            ] {
                out.push_str(part);
            }
        } else {
            out.push_str("![Database changes]");
            out.push_str(&drawn);
        }
    }
    out + &listed
}

fn tz_offset(epoch: i64) -> i64 {
    Local
        .timestamp_opt(epoch, 0)
        .single()
        .map_or(0, |m| i64::from(m.offset().local_minus_utc()))
}

/// The chart and its summary, in the time zone of the first session.
fn drawn(
    rows: &[Interval],
    states: Option<&[nightshift_domain::time_states::Claim]>,
    name: &str,
    date: &str,
) -> Option<(Option<String>, String)> {
    let first = rows
        .iter()
        .filter_map(|r| r.start.parse::<i64>().ok())
        .min();
    let tz = first.map_or(0, tz_offset);
    timeline(rows, states, &Colours::read(COLOURS), tz, name, date)
}

/// The timeline image link and the summary; the chart is written to `svg`, or removed.
fn timeline_text(
    rows: &[Interval],
    states: Option<&[nightshift_domain::time_states::Claim]>,
    svg: &Path,
    name: &str,
    date: &str,
) -> (String, String) {
    match drawn(rows, states, name, date) {
        None => {
            remove_stale(svg);
            (String::new(), String::new())
        }
        Some((None, summary)) => {
            remove_stale(svg);
            (String::new(), summary)
        }
        Some((Some(body), summary)) => match write::replace(svg, &body) {
            Ok(()) => ("![Timeline](./timeline.svg)\n\n".to_owned(), summary),
            Err(_) => (String::new(), summary),
        },
    }
}

/// What a shift's records say about where its time went: the claims, when there are any to draw,
/// and the event ids its streams disagree about.
#[derive(Default)]
struct Time {
    claims: Option<Vec<nightshift_domain::time_states::Claim>>,
    conflicts: Vec<String>,
}

impl Time {
    fn of(site: &Site) -> Self {
        let (claims, conflicts) = crate::time_states::claims(site);
        let recorded = !claims.is_empty() || !crate::events::read(site).events.is_empty();
        Self {
            claims: recorded.then_some(claims),
            conflicts,
        }
    }
}

/// What the receipts contribute to an index.
struct Gathered {
    rows: Vec<Row>,
    intervals: Vec<Interval>,
    nav: Vec<PathBuf>,
    tokens: [i128; 5],
    work: i128,
    pause: i128,
    measured: String,
    any_usage: bool,
    usage_off: bool,
    time_off: bool,
    turns: String,
    private: BTreeSet<String>,
}

impl Gathered {
    /// Give each item's receipt the time its workers spent in each state, from the shift's claims
    /// laid over that item's sessions. A receipt the block cannot be written to keeps its text.
    fn write_state_totals(&self, claims: &[nightshift_domain::time_states::Claim]) {
        use nightshift_domain::time_states::{accumulated, worker_lanes, Session, State};
        for (receipt, row) in self.nav.iter().zip(&self.rows) {
            let sessions: Vec<Session> = self
                .intervals
                .iter()
                .filter(|i| i.label == row.label)
                .filter_map(Interval::session)
                .collect();
            if sessions.is_empty() || !receipt.is_file() {
                continue;
            }
            let totals = accumulated(&worker_lanes(claims, &sessions));
            let body = State::ALL.iter().fold(
                String::from("| Where the time went | |\n| --- | --- |\n"),
                |mut out, state| {
                    if let Some(secs) = totals.get(state).filter(|s| **s > 0) {
                        use std::fmt::Write as _;
                        nightshift_domain::put!(
                            out,
                            "| {} | {} |\n",
                            state.label(),
                            nightshift_domain::session_words::duration(&secs.to_string())
                        );
                    }
                    out
                },
            );
            if let Err(e) = crate::receipt_files::write_block(receipt, "time-states", &body) {
                eprintln!(
                    "ns: the time states were not written to {}: {e}",
                    receipt.display()
                );
            }
        }
    }

    /// Nothing gathered yet, in a folder whose evidence folders `private` stay on this computer.
    fn new(private: BTreeSet<String>) -> Self {
        Self {
            rows: Vec::new(),
            intervals: Vec::new(),
            nav: Vec::new(),
            tokens: [0; 5],
            work: 0,
            pause: 0,
            measured: "00000".to_owned(),
            any_usage: false,
            usage_off: false,
            time_off: false,
            turns: String::new(),
            private,
        }
    }

    fn add(
        &mut self,
        dir: &Path,
        receipt: &Path,
        label: &str,
        state: &str,
        owner: &str,
        cells: &Cells,
    ) {
        for (sum, v) in self.tokens.iter_mut().zip(cells.tokens) {
            *sum += v;
        }
        self.work += cells.work;
        self.pause += cells.pause;
        self.measured = index::flags_or(&self.measured, &cells.measured);
        match cells.usage.as_str() {
            "off" => self.usage_off = true,
            "—" => {}
            _ => self.any_usage = true,
        }
        let text = record_files::shown(receipt);
        for reading in nightshift_domain::receipt_cells::shared_readings(&text) {
            self.turns.push_str(&reading.join(" "));
            self.turns.push('\n');
        }
        self.turns.push('\n');
        if cells.time == "off" {
            self.time_off = true;
        }
        let data = session_data(receipt).unwrap_or_default();
        let facts = index::span_facts(&data, owner);
        self.intervals.extend(index::intervals(label, owner, &data));
        let name = receipt
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        self.rows.push(Row {
            label: label.to_owned(),
            state: state.to_owned(),
            worker: index::workers_cell(&facts),
            usage: cells.usage.clone(),
            link: cell(dir, &name, &self.private),
            time: cells.time.clone(),
        });
        self.nav.push(receipt.to_path_buf());
    }

    fn page(&self, date: &str, dir: &Path, shift_name: &str, time: &Time) -> String {
        let mut out = index::head(
            date,
            &morning_names(dir),
            is_plain_file(&dir.join("shift-map.md")),
        );
        let (chart, summary) = timeline_text(
            &self.intervals,
            time.claims.as_deref(),
            &dir.join(TIMELINE_FILE),
            shift_name,
            date,
        );
        out.push_str(&chart);
        if !time.conflicts.is_empty() {
            use std::fmt::Write as _;
            nightshift_domain::put!(
                out,
                "The event logs disagree about {} event(s), each kept as first read: {}.\n\n",
                time.conflicts.len(),
                time.conflicts.join(", ")
            );
        }
        out.push_str("| Item | State | Agent | **Usage** | **Time** | Receipt |\n| --- | --- | --- | --- | --- | --- |\n");
        out.push_str(&index::rows(&self.rows));
        let usage = index::total_cell(
            &index::usage_total(self.tokens, &self.measured, self.any_usage, &self.turns),
            self.usage_off,
        );
        let time = index::total_cell(&time_cell(self.work, self.pause), self.time_off);
        out.push_str(&index::totals_row(&usage, &time));
        if !summary.is_empty() {
            for part in ["\n", summary.as_str(), "\n"] {
                out.push_str(part);
            }
        }
        out.push_str(&database_lines(dir, &self.nav));
        out
    }
}

/// One navigation line under each existing receipt's heading, in index order, with the way back to
/// what its item in `list` came from.
///
/// # Errors
/// A receipt could not be rewritten.
pub fn stamp_nav(dir: &Path, nav: &[PathBuf], list: Option<&Path>) -> io::Result<()> {
    if !is_plain_file(&dir.join("README.md")) {
        return Ok(());
    }
    let morning = morning_names(dir).pop().unwrap_or_default();
    let have: Vec<&PathBuf> = nav.iter().filter(|p| is_plain_file(p)).collect();
    let name = |p: &PathBuf| {
        p.file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned())
    };
    for (i, receipt) in have.iter().enumerate() {
        let prev = if i == 0 {
            String::new()
        } else {
            name(have[i - 1])
        };
        let next = have.get(i + 1).map_or_default(|p| name(p));
        let mut line = index::nav_line(&prev, &next, &morning);
        let id = nightshift_domain::decision::file_id(&name(receipt)).unwrap_or_default();
        for link in list
            .filter(|_| !id.is_empty())
            .map_or_default(|list| crate::trail::behind(list, receipt, &id))
        {
            line.push_str(" · ");
            line.push_str(&link);
        }
        unless_damaged(receipt, set_nav(receipt, &line))?;
    }
    Ok(())
}

fn set_nav(receipt: &Path, line: &str) -> io::Result<()> {
    let text = fs::read_to_string(receipt)?;
    let updated = nightshift_domain::nav::set(&text, line);
    if updated == text {
        return Ok(());
    }
    rewrite_keeping_time(receipt, &updated)
}

/// How a change of `receipt` went. One with a byte that is no text is left as it is and named, so
/// the shift's other receipts and their index still get theirs.
fn unless_damaged(receipt: &Path, done: io::Result<()>) -> io::Result<()> {
    match done {
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            eprintln!(
                "nightshift: {} is not updated, since part of it is not text: {e}",
                receipt.display()
            );
            Ok(())
        }
        done => done,
    }
}

/// Rewrite a live receipts folder's index from the punch list and the receipts. With
/// `remaining`, only what the folder still needs is listed: every open item and every ticked item
/// whose receipt is still there, and the index goes when nothing is left.
///
/// # Errors
/// A receipt could not be refreshed or read, or its navigation line written.
pub fn write_index(site: &Site, remaining: bool) -> io::Result<()> {
    let dir = crate::receipts::dir(site);
    if remaining {
        if !dir.is_dir() {
            return Ok(());
        }
    } else if fs::create_dir_all(&dir).is_err() {
        return Ok(());
    }
    let Some(index_file) = site.path("receipts-index") else {
        return Ok(());
    };
    if is_link(&dir) || is_link(&index_file) {
        return Ok(());
    }
    let armed = site
        .path("armed")
        .is_some_and(|a| a.exists() || is_link(&a));
    if !armed {
        crate::receipt_ledger::rename_receipts(site)?;
    }
    let date = shift_date(site);
    let owner = owner_shift(&dir);
    let punch = punch_text(site);
    let g = gather(site, &dir, &punch, &owner, remaining, true)?;
    let time = Time::of(site);
    if let Some(claims) = &time.claims {
        g.write_state_totals(claims);
    }
    if remaining && g.rows.is_empty() {
        remove_stale(&index_file);
        remove_stale(&dir.join(TIMELINE_FILE));
        shift_page(site);
        return Ok(());
    }
    let page = g.page(
        &date,
        &dir,
        &nightshift_domain::punch::shift_name(&punch),
        &time,
    );
    write::replace(&index_file, &page)?;
    let stamped = stamp_nav(&dir, &g.nav, site.path("punch-list").as_deref());
    shift_page(site);
    stamped
}

/// Every item receipt of the shift, gathered: its row, its sessions and its usage. `refreshing`
/// brings each receipt's usage up to date first.
fn gather(
    site: &Site,
    dir: &Path,
    punch: &str,
    owner: &str,
    remaining: bool,
    refreshing: bool,
) -> io::Result<Gathered> {
    let private = if refreshing {
        private_evidence(site, dir)
    } else {
        BTreeSet::new()
    };
    let mut g = Gathered::new(private);
    for item in nightshift_domain::punch::items(punch) {
        let id = (!item.id.is_empty()).then_some(item.id.as_str());
        let receipt = dir.join(format!(
            "{}.md",
            crate::receipts::base(site, &item.label, id)
        ));
        if remaining && item.state.as_str() == "ticked" && !receipt.is_file() {
            continue;
        }
        if refreshing {
            unless_damaged(&receipt, refresh(&receipt))?;
        }
        let cells = usage_cells(&receipt);
        g.add(
            dir,
            &receipt,
            &item.label,
            item.state.as_str(),
            owner,
            &cells,
        );
    }
    Ok(g)
}

/// Every session interval of the shift's items and what it has in hand now, read without writing
/// anything.
#[must_use]
pub fn shift_intervals(site: &Site) -> Vec<Interval> {
    let dir = crate::receipts::dir(site);
    let owner = owner_shift(&dir);
    let mut out =
        gather(site, &dir, &punch_text(site), &owner, false, false).map_or_default(|g| g.intervals);
    out.extend(
        crate::gate_usage::all_in_hand(site)
            .iter()
            .flat_map(|own| index::intervals(&own.label, &owner, &own.line)),
    );
    out
}

/// The shift's timeline as its records tell it now, with the work in hand. `None` when there is
/// nothing to draw, or when the shift is over and its time was recorded on another computer: the one
/// in its receipts folder tells more then.
#[must_use]
pub fn timeline_now(site: &Site) -> Option<String> {
    let time = Time::of(site);
    if time.claims.is_none() && !site.is_live() {
        return None;
    }
    let rows = shift_intervals(site);
    let name = nightshift_domain::punch::shift_name(&punch_text(site));
    drawn(&rows, time.claims.as_deref(), &name, &shift_date(site))?.0
}

fn punch_text(site: &Site) -> String {
    site.path("punch-list")
        .and_then(|p| crate::punch_file::read(&p).ok())
        .unwrap_or_default()
}

/// The shift's overview page follows its index; a page that cannot be written leaves the index.
fn shift_page(site: &Site) {
    if let Err(e) = crate::shift_page::write_page(site) {
        eprintln!("ns: the shift's page was not written: {e}");
    }
}

/// The item receipts filed in `dir`, by the item each names, in item order.
fn filed_receipts(dir: &Path) -> Vec<(String, PathBuf)> {
    let skip = |n: &str| {
        n == "README.md"
            || n == "shift-map.md"
            || n == "architecture.md"
            || n.starts_with("morning-")
            || n.starts_with("x-")
            || n.ends_with(".original.md")
    };
    let mut keyed: Vec<(String, String, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            is_plain_file(p)
                && p.extension().is_some_and(|x| x == "md")
                && p.file_name().is_some_and(|n| !skip(&n.to_string_lossy()))
        })
        .filter_map(|p| {
            let text = record_files::shown(&p);
            // An earlier version's receipt names its item in a comment, with no heading.
            let label = text
                .lines()
                .map(str::trim_end)
                .find_map(|l| {
                    l.strip_prefix("# ")
                        .or_else(|| l.strip_prefix("<!-- item: ")?.strip_suffix(" -->"))
                })?
                .split(" <!-- ")
                .next()?
                .to_owned();
            (!label.is_empty()).then(|| {
                let key = format!("{}\t{label}\t{}", index::order_key(&label), p.display());
                (key, label, p)
            })
        })
        .collect();
    keyed.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    keyed.into_iter().map(|(_, l, p)| (l, p)).collect()
}

/// Write the index of a filed receipts folder from the receipts it holds; `open` names the
/// receipts whose item is still open. A folder with no item receipt gets no index.
///
/// # Errors
/// A receipt's navigation line could not be written.
pub fn write_archive_index(site: &Site, dir: &Path, date: &str, open: &[String]) -> io::Result<()> {
    let index_file = dir.join("README.md");
    if !is_plain_folder(dir) || is_link(&index_file) {
        return Ok(());
    }
    let filed = dir.parent().unwrap_or(dir);
    let owner = match owner_shift(dir) {
        owner if owner.is_empty() => crate::filed_shift::live_name(site.table(), filed)?,
        owner => owner,
    };
    let mut g = Gathered::new(private_evidence(site, dir));
    for (label, receipt) in filed_receipts(dir) {
        let name = receipt
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let state = if open.contains(&name) {
            "open"
        } else {
            "ticked"
        };
        g.add(dir, &receipt, &label, state, &owner, &usage_cells(&receipt));
    }
    if g.rows.is_empty() {
        remove_stale(&dir.join(TIMELINE_FILE));
        return Ok(());
    }
    if let Err(e) = write::replace(&index_file, &g.page(date, dir, "", &Time::default())) {
        eprintln!(
            "ns: the archive index {} was not written: {e}",
            index_file.display()
        );
        return Ok(());
    }
    let list = dir.parent().and_then(|group| {
        [CONTRACT_FILE, ONE_FILE_LIST]
            .map(|list| group.join(list))
            .into_iter()
            .find(|list| list.is_file())
    });
    stamp_nav(dir, &g.nav, list.as_deref())
}
