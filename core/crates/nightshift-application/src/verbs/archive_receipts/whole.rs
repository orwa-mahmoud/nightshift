//! An ended shift filed whole, in one move of its folder.

use std::fmt::Write as _;

use nightshift_infra::archive_filing::{Fatal, Filing, Leaves};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::{
    archive_files as files, archive_journal, receipts, receipts_index, shift_folder, shift_history,
    shift_page, shifts, unfinished,
};

use super::parts::{
    file_own, file_punch_list, file_receipts, file_set_aside, file_set_aside_closed, open_count,
    redraw_live, refuse_retire, repoint, review_sources,
};
use super::target::{filed, pages_under, target, Target};
use super::worktrees::release_shift_worktree;
use super::{
    exists_or_link, fail, fatal, filing, filing_date, label, note_started, ready_to_rotate,
    rebuild, report, resumed_page, stays_whole, Opts, VERB,
};
use crate::verbs::archive_final::{Whole, INCOMPLETE};

/// Refuse what is done only to a shift that has ended.
fn only_once_ended(o: &Opts, armed: bool) -> Result<(), u8> {
    if !o.retire.is_empty() {
        return Err(refuse_retire(armed));
    }
    if !o.close.is_empty() {
        return Err(fail(
            "refuse to close an item before the shift has ended",
            2,
        ));
    }
    Ok(())
}

/// Refuse a shift another clone works. The marks of an end stay in the clone that ended the shift,
/// so one that came with a pull reads as live, and a copy filed for it would be a second one in the
/// shared archive.
fn only_this_clones(site: &Site, run: &str) -> Result<(), u8> {
    if shifts::from_another_clone(site, run) {
        let why = shifts::started_elsewhere(run);
        return Err(fail(&format!("{why}; file it there"), 2));
    }
    Ok(())
}

pub(super) fn file(site: &Site, o: &Opts) -> Result<(), u8> {
    let run = site.selected_shift().unwrap_or_default();
    if let Some(parent) = site.parent_shift() {
        println!("{VERB}: nothing to file for {run}: it is {} in the shift {parent}, whose records hold its work and are filed with it", nightshift_domain::agent_line::words(&run));
        return Ok(());
    }
    let date = filing_date(o)?;
    if let Some(why) = stays_whole(site, o) {
        println!("{VERB}: {why}");
        return Ok(());
    }
    let armed = site.path("armed").is_some_and(|a| exists_or_link(&a));
    let ended = site.path("ended").is_some_and(|e| is_plain_file(&e));
    // A filing of the whole shift that was begun goes on as itself, whatever has moved since.
    let begun = archive_journal::of(site, &run).filter(|j| j.whole);
    // A stopped shift whose session never came back to clock out is over too.
    let stopped = site.path("stop").is_some_and(|s| is_plain_file(&s));
    let armed = armed && !stopped;
    let rotate = !armed && (ended || stopped || begun.is_some());
    if rotate {
        ready_to_rotate(site, &run, o, begun.as_ref())?;
    } else {
        only_this_clones(site, &run)?;
        only_once_ended(o, armed)?;
    }
    rebuild(site);
    let t = target(site, &date, rotate, begun.as_ref())?;
    if rotate {
        if let Err(why) = nightshift_infra::resources::release_all(site, &run) {
            eprintln!("{VERB}: {why}");
        }
    }
    let whole = whole_shift(site, &run, &t, (begun.as_ref(), o), &date);
    if let Some(whole) = whole.filter(|_| rotate) {
        return file_whole(&whole, &t, o);
    }
    file_closed(site, o, (&run, &date, rotate), &t)?;
    // One that is armed no more and has nothing left to do waits for the same, and so does one that
    // was never started and is to be filed for good.
    if armed || (!rotate && (o.carry || shift_history::finished(site))) {
        println!("{VERB}: {}", not_over(site, &run, o.carry));
    }
    Ok(())
}

/// Why a shift nobody ended stays where it is, and what files it: one with nothing left to do waits
/// only for its clock-out, which no session may come back to make, and one to file `for_good` for
/// its owner to stop it.
fn not_over(site: &Site, run: &str, for_good: bool) -> String {
    let punch = site.path("punch-list").unwrap_or_default();
    let (name, flag) = if run.is_empty() {
        ("the shift".to_owned(), String::new())
    } else {
        (run.to_owned(), format!(" --shift {run}"))
    };
    if matches!(open_count(&punch), Some((0, 0))) {
        format!("{name} stays live: every item is done, but it never clocked out. Run ns stop-shift{flag}, then ns {VERB}{flag}")
    } else {
        let how = if for_good {
            format!(". To file it for good, run ns stop-shift{flag}, then ns {VERB}{flag} --carry-forward")
        } else {
            String::new()
        };
        format!("{name} stays live: it has not ended, so only what is closed was copied{how}")
    }
}

/// What still works on the ended shift `run`, which nothing is taken from until it is done.
pub(super) fn still_at_work(site: &Site, run: &str) -> Option<String> {
    let rel = nightshift_domain::layout::shift_dir(site.state(), run)?;
    shift_folder::at_work(site, &site.state().root().join(rel))
}

/// Finish what an interrupted change left of the shift's records, before any of them is read.
pub(super) fn recover_records(
    site: &Site,
    run: &str,
    begun: Option<&archive_journal::Journal>,
) -> Result<(), u8> {
    unfinished::settle(site).map_err(|e| {
        eprintln!("{VERB}: incomplete: {e}");
        INCOMPLETE
    })?;
    let root = site.state().root();
    let live = root
        .join(nightshift_domain::layout::SHIFTS_FOLDER)
        .join(run);
    let filed = begun.map_or_else(|| live.clone(), |j| root.join(&j.dest));
    shift_folder::recover_records(site, &live, &filed).map_err(|e| {
        eprintln!("{VERB}: incomplete: a record was left half changed: {e}");
        INCOMPLETE
    })
}

/// Say that nothing was filed or changed because `who` still works, and how to file it then.
pub(super) fn not_begun(run: &str, who: &str, o: &Opts, begun: bool) -> u8 {
    let again = if begun {
        format!("ns repair archive --shift {run}")
    } else {
        let mut again = format!("ns {VERB} --shift {run}");
        for name in &o.retire {
            again.push_str(" --retire ");
            again.push_str(name);
        }
        if o.carry {
            again.push_str(" --carry-forward");
        }
        for (item, closing) in &o.close {
            let _ = write!(again, " --close '{item}={}'", closing.key());
        }
        again
    };
    eprintln!(
        "{VERB}: incomplete: {who}, so nothing of {run} was filed and nothing was changed\n{VERB}: let it end, or stop it with ns stop-shift, then run: {again}"
    );
    INCOMPLETE
}

/// The shift as one folder to file; `None` in a workspace that keeps one shift.
fn whole_shift<'a>(
    site: &'a Site,
    run: &'a str,
    t: &'a Target,
    (begun, o): (Option<&'a archive_journal::Journal>, &'a Opts),
    date: &'a str,
) -> Option<Whole<'a>> {
    if !site.keeps_shifts() || run.is_empty() {
        return None;
    }
    let rel = nightshift_domain::layout::shift_dir(site.state(), run)?;
    Some(Whole {
        site,
        run,
        shift_id: &t.shift_id,
        live: site.state().root().join(rel),
        filed: t.group.clone(),
        date: begun.map_or(date, |j| j.date.as_str()),
        leftover: begun.is_some_and(|j| j.leftover),
        close: begun
            .map(|j| j.close.as_slice())
            .filter(|_| o.close.is_empty())
            .unwrap_or(&o.close),
    })
}

/// File the whole shift, its page written first from every record it has.
fn file_whole(whole: &Whole<'_>, t: &Target, o: &Opts) -> Result<(), u8> {
    let unknown: Vec<&String> = o.retire.iter().filter(|name| !whole.holds(name)).collect();
    if !unknown.is_empty() {
        eprintln!("{VERB}: refused to retire — the shift has no such record:");
        for name in unknown {
            eprintln!("  {name}");
        }
    }
    prepare(whole.site, whole.run, t, (whole.date, o), (true, true));
    file_set_aside(whole.site);
    match whole.file() {
        0 => Ok(()),
        code => Err(code),
    }
}

/// File what is closed of a shift that has not ended, as copies; and, in a workspace that keeps one
/// shift, move the closed records of one that has.
fn file_closed(
    site: &Site,
    o: &Opts,
    (run, date, rotate): (&str, &str, bool),
    t: &Target,
) -> Result<(), u8> {
    prepare(site, run, t, (date, o), (rotate, false));
    let mut f = filing(site, t, rotate, &o.retire)?;
    if let Err((code, message)) = file_closed_records(site, &mut f, (run, rotate), (o, t)) {
        // A filing that has ended its shift and begun to move records is one to finish.
        if !rotate {
            return Err(fatal((code, message)));
        }
        f.kept
            .push(format!("{message}; what follows it was not filed"));
        report(&f, &[], &[]);
    }
    // A record that stays though it was to be filed, because it could not be written or a
    // different one is filed under its name, leaves the note for a later resume.
    if f.kept.is_empty() {
        if rotate {
            archive_journal::close(site, run);
        }
        return Ok(());
    }
    let what = if run.is_empty() { "the shift" } else { run };
    let shift = if run.is_empty() {
        String::new()
    } else {
        format!(" --shift {run}")
    };
    let again = if rotate {
        format!("ns repair archive{shift}")
    } else {
        format!("ns {VERB}{shift}")
    };
    eprintln!(
        "{VERB}: incomplete: the filing of {what} is not finished. Nothing is lost: put right what is named above, then run: {again}"
    );
    Err(INCOMPLETE)
}

/// Every closed record filed, the pages that follow them drawn, and what was done told.
fn file_closed_records(
    site: &Site,
    f: &mut Filing,
    (run, rotate): (&str, bool),
    (o, t): (&Opts, &Target),
) -> Result<(), Fatal> {
    let open = receipts::item_names(site, false);
    let prefiled = pages_under(&t.group, true);
    let mut lines: Vec<String> = Vec::new();
    file_records(site, f, t, (rotate, &open), &mut lines)?;
    let label = label(site, t);
    let repointed: Vec<String> = ["punch-list", "snag-log", "parking-lot", "plan-record"]
        .iter()
        .map(|k| filed(site, k))
        .collect();
    review_sources(site, f, &label)?;
    files::check_pointers(site)
        .map_err(|_| (2, format!("{VERB}: could not check the filed pointers")))?;
    if rotate {
        file_punch_list(site, f, &mut lines);
        release_shift_worktree(site);
    }
    // Before the index, which writes each filed receipt's links as they read from the archive.
    let copies = f.copies.standing();
    let unnoted = |e: std::io::Error| (2, format!("{VERB}: the copies were not noted: {e}"));
    repoint(f, site, &prefiled, &repointed);
    f.copies.renew(&copies).map_err(unnoted)?;
    if f.dest.is_dir() {
        if let Err(e) = receipts_index::write_archive_index(
            site,
            &f.dest,
            &receipts_index::shift_date(site),
            &open,
        ) {
            eprintln!("{VERB}: the archive index was not written: {e}");
        }
    }
    f.copies.renew(&copies).map_err(unnoted)?;
    let run_rel = nightshift_domain::layout::shift_dir(site.state(), run)
        .unwrap_or_else(|| format!("{}/{run}", nightshift_domain::layout::SHIFTS_FOLDER));
    redraw_live(site, &t.group, &run_rel);
    report(f, &o.retire, &lines);
    Ok(())
}

/// Readies the filing: keeps filed raw data out of the receipts repository, writes the records of a
/// shift that never ended as others may read them and, for a shift that rotates, writes its run page
/// unless a resumed filing has it, and notes the filing began.
fn prepare(
    site: &Site,
    run: &str,
    t: &Target,
    (date, o): (&str, &Opts),
    (rotate, whole): (bool, bool),
) {
    if let Err(e) = nightshift_infra::receipts_ignore::complete(site) {
        eprintln!(
            "{VERB}: {} could not be completed, so the receipts repository may take in the raw data of filed shifts ({e})",
            site.name("gitignore")
        );
    }
    // The end of a shift does this too, and a shift can be filed without one.
    if !site.path("ended").is_some_and(|f| f.is_file()) {
        nightshift_infra::shared_records::settle(site);
    }
    if !rotate {
        return;
    }
    if !resumed_page(site, run, t) {
        if let Err(e) = shift_page::write_page(site) {
            eprintln!("{VERB}: the shift's page was not written: {e}");
        }
    }
    note_started(site, run, t, date, (o, whole));
}

/// Files the receipts of the `open` items, the shift's own records when it rotates, what was set
/// aside, and the previous report.
fn file_records(
    site: &Site,
    f: &mut Filing,
    t: &Target,
    (rotate, open): (bool, &[String]),
    lines: &mut Vec<String>,
) -> Result<(), Fatal> {
    file_receipts(f, open)?;
    if rotate {
        file_own(site, f, t, lines)?;
    }
    file_set_aside_closed(site, f, &t.group)?;
    if let Some(report) = site
        .table()
        .path_at(0, "previous-report")
        .map(|r| f.ns.join(r))
        .filter(|r| is_plain_file(r))
    {
        f.file_one(&report, &t.group, Leaves::Closed)?;
    }
    Ok(())
}
