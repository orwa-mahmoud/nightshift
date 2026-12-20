//! What Doctor says about the records: the shift policy, an interrupted install, the punch list,
//! the receipts, what is staged and the inbox.

use super::{
    count_boxes, first_line, fs, inbox, is_plain_file, open_boxes_anywhere, policy_view, provision,
    shift_records, status, Act, PathBuf, Report, Seen, ShiftPolicy, Site, REVIEW_DISPOSITIONS,
};

/// The resolved policy lines, after the snapshot's own check.
pub(super) fn policy(r: &mut Report, site: &Site) -> Vec<String> {
    if let ShiftPolicy::Malformed(why) = policy_view::shift_policy(site) {
        r.warn(format!("shift-policy.json is malformed ({why}); the shift resolves to built-in defaults and rules only"));
        r.act(Act::Confirm, "repair the named field in shift-policy.json, or delete the file so the next Start writes safe defaults");
    }
    policy_view::settings(site)
        .0
        .iter()
        .map(policy_view::table_line)
        .collect()
}

/// An install that stopped mid-flight, as the recovery agent diagnoses it.
pub(super) fn provisioning(r: &mut Report, site: &Site) {
    let Some(tx) = site.path("provision-transaction") else {
        return;
    };
    if fs::symlink_metadata(&tx).is_err() {
        return;
    }
    let inspect = format!(
        "inspect {} and {}/, restore by hand or run ns provision rollback after fixing the target, then Start again",
        site.name("provision-transaction"),
        site.name("provision-baseline")
    );
    match provision::diagnose(site).and_then(|l| {
        l.split_once('\t')
            .map(|(k, t)| (k.to_owned(), t.to_owned()))
    }) {
        Some((kind, text)) if kind == "provable" => r.fact(text),
        Some((_, text)) => {
            r.warn(format!("{text}; Start will refuse to arm"));
            r.act(Act::Confirm, inspect);
        }
        None => {
            r.broken("provision-transaction.json cannot be read; Start will refuse to arm");
            r.act(Act::Confirm, inspect);
        }
    }
}

pub(super) fn plain(path: Option<PathBuf>) -> String {
    path.and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default()
}

/// The punch list, the plan room, the preflight gaps, receipts and staged work.
pub(super) fn punch(
    r: &mut Report,
    site: &Site,
    link: &str,
    seen: &mut Seen,
    unusable: bool,
) -> (usize, usize, usize) {
    punch_counts(r, site, seen);
    if let Some(room) = site.path("plan-room").filter(|p| is_plain_file(p)) {
        let bound = first_line(&room).unwrap_or_default().replace('\r', "");
        if bound.is_empty() {
            r.fact("plan room open, waiting for its conversation");
        } else {
            r.fact(format!("plan room open, bound to conversation {bound}"));
        }
    }
    if link != "invalid" {
        let needs = crate::preflight_needs::read(site, false);
        let lines: Vec<&str> = needs.lines().collect();
        if let (Some(first), Some(last)) = (lines.first(), lines.last()) {
            r.fact(*first);
            r.fact(*last);
        }
    }
    receipt_lines(r, site, unusable);
    staged_counts(r, site)
}

/// The punch list's open, ticked and stopped boxes, or that it is missing.
pub(super) fn punch_counts(r: &mut Report, site: &Site, seen: &mut Seen) {
    let path = site.path("punch-list");
    if !path.as_ref().is_some_and(|p| p.is_file()) {
        // A site that keeps shifts has no punch list between them: the last one is filed.
        let current = crate::state_dir::kind(site.workspace())
            == nightshift_domain::state_kind::StateKind::Current;
        if current
            && site.keeps_shifts()
            && nightshift_domain::layout::shifts(site.state()).is_empty()
        {
            r.fact("no shift on the site");
            return;
        }
        r.broken("punch-list.md is missing");
        return;
    }
    let text = plain(path);
    seen.open = count_boxes(&text, ' ');
    seen.ticked = count_boxes(&text, 'x');
    let stopped = count_boxes(&text, '-');
    if stopped > 0 {
        r.fact(format!(
            "punch list open={} ticked={} stopped={stopped}",
            seen.open, seen.ticked
        ));
    } else {
        r.fact(format!(
            "punch list open={} ticked={}",
            seen.open, seen.ticked
        ));
    }
}

/// The completion record, and the ticked items whose receipt has no text.
pub(super) fn receipt_lines(r: &mut Report, site: &Site, unusable: bool) {
    if !shift_records::receipts_enabled(site) {
        r.fact("completion record none; the owner disabled receipts");
        return;
    }
    r.fact("completion record per-item receipt");
    if unusable {
        return;
    }
    let missing = status::missing_model_text(site);
    if missing > 0 {
        r.fact(format!("receipts missing model text {missing}"));
        r.warn(format!("{missing} ticked items have no receipt text; each item completes through its receipt file"));
        r.act(
            Act::Confirm,
            format!(
                "write the missing receipts under {}/; Doctor does not rewrite the punch list",
                site.name("receipts")
            ),
        );
    }
}

/// The staged Hunt orders, drafting-table items and waiting plans, each told when there are any.
pub(super) fn staged_counts(r: &mut Report, site: &Site) -> (usize, usize, usize) {
    let orders = open_boxes_anywhere(&plain(site.path("work-orders")));
    if orders > 0 {
        r.fact(format!("pending Hunt work orders={orders}"));
    }
    let waiting = crate::drafts::waiting(site);
    let drafts = waiting.drafts;
    if drafts > 0 {
        r.fact(format!("staged drafts={drafts}"));
    }
    if waiting.ideas > 0 {
        r.fact(format!("staged ideas={}", waiting.ideas));
    }
    for (line, text) in crate::drafts::strays(site) {
        r.fact(format!(
            "{} line {line} is no draft and no idea, so it stays there as it is: {text}",
            site.name("drafting-table")
        ));
    }
    let plans = status::plan_count(site);
    if plans > 0 {
        r.fact(format!("plans waiting={plans}"));
    }
    (orders, drafts, plans)
}

/// Inbox entries Archive would never file, and snags still live.
pub(super) fn inbox_lines(r: &mut Report, site: &Site) {
    let mut strays = 0;
    for key in ["parking-lot", "snag-log"] {
        let text = site
            .path(key)
            .filter(|p| is_plain_file(p))
            .and_then(|p| fs::read_to_string(p).ok());
        let Some(text) = text else { continue };
        for (line, stray) in inbox::read(&text).strays() {
            r.warn(format!(
                "{} line {line} is not a `- ` bullet, so Archive never files it: {stray}",
                site.name(key)
            ));
            strays += 1;
        }
    }
    if strays > 0 {
        r.act(Act::Confirm, "rewrite each inbox entry Doctor names as one `- ` bullet, keeping its text; Doctor does not edit the inbox");
    }
    if let Some(text) = site
        .path("snag-log")
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
    {
        for (line, first) in inbox::read(&text).open(REVIEW_DISPOSITIONS) {
            r.fact(format!(
                "{} line {line} has no disposition, so Archive keeps it live: {}",
                site.name("snag-log"),
                first.replace('\r', "")
            ));
        }
    }
}
