//! What Doctor says about the records: the shift policy, an interrupted install, the punch list,
//! the receipts, what is staged and the inbox.

use super::{
    command, count_boxes, fs, inbox, is_plain_file, open_boxes_anywhere, policy_view, provision,
    shift_records, status, Act, Report, Seen, ShiftPolicy, Site, REVIEW_DISPOSITIONS,
};
use crate::project::paths::shown;
use crate::record::records_move;
use crate::record::said::said;
use crate::record::snags;
use crate::shift::status::plain_or_read;
use crate::system::fs::OnDisk as _;

/// The resolved policy lines, after the snapshot's own check.
pub(super) fn policy(r: &mut Report, site: &Site) -> Vec<String> {
    if let ShiftPolicy::Malformed(why) = policy_view::shift_policy(site) {
        r.warn(said!(
            "policyMalformed",
            "shift-policy.json is malformed ({why}); the shift resolves to built-in defaults and rules only",
            why = why
        ));
        r.act(
            Act::Confirm,
            said!(
                "policyMalformed",
                "repair the named field in shift-policy.json, or delete the file so the next Start writes safe defaults"
            ),
        );
    }
    policy_view::settings(site)
        .0
        .iter()
        .map(|s| policy_view::table_line(site, s))
        .collect()
}

/// A move of the records folder that was cut short once the folder was in its new place.
pub(super) fn moved(r: &mut Report, site: &Site) {
    let Some(was) = records_move::unfinished(site) else {
        return;
    };
    let records = shown(site.state().root());
    r.warn(said!(
        "recordsUnfinished",
        "the records moved from {was} to {records}, and something still names the earlier place",
        was = shown(&was),
        records = records
    ));
    r.act(
        Act::Confirm,
        said!(
            "recordsUnfinished",
            "finish the move with {command}",
            command = format!("{} \"{records}\" --apply", command("records-folder move"))
        ),
    );
}

/// An install that stopped mid-flight, as the recovery agent diagnoses it.
pub(super) fn provisioning(r: &mut Report, site: &Site) {
    let Some(tx) = site.path("provision-transaction") else {
        return;
    };
    if !tx.is_named() {
        return;
    }
    let inspect = || {
        said!(
            "provisionInspect",
            "inspect {record} and {baseline}/, restore by hand or run ns provision rollback after fixing the target, then Start again",
            record = site.name("provision-transaction"),
            baseline = site.name("provision-baseline")
        )
    };
    match provision::diagnosis(site) {
        Some(provision::Diagnosis::Read {
            stage,
            capability,
            provable: true,
        }) => r.fact(said!(
            "provisionProvable",
            "provision transaction stage={stage} capability={capability} baseline=provable",
            stage = stage,
            capability = capability
        )),
        Some(provision::Diagnosis::Read {
            stage, capability, ..
        }) => {
            r.warn(said!(
                "provisionUnprovable",
                "provision transaction stage={stage} capability={capability} baseline=unprovable; Start will refuse to arm",
                stage = stage,
                capability = capability
            ));
            r.act(Act::Confirm, inspect());
        }
        Some(provision::Diagnosis::Malformed(field)) => {
            r.warn(said!(
                "provisionMalformed",
                "provision-transaction.json is malformed ({field}); Start will refuse to arm",
                field = field
            ));
            r.act(Act::Confirm, inspect());
        }
        None => {
            r.broken(said!(
                "provisionUnreadable",
                "provision-transaction.json cannot be read; Start will refuse to arm"
            ));
            r.act(Act::Confirm, inspect());
        }
    }
}

/// The punch list, the plan room, the preflight gaps, receipts and staged work.
pub(super) fn punch(
    r: &mut Report,
    site: &Site,
    seen: &mut Seen,
    unusable: bool,
) -> (usize, usize, usize) {
    punch_counts(r, site, seen);
    for conversation in crate::planning::plan_room::conversations(site) {
        r.fact(said!(
            "planRoomBound",
            "plan room open, bound to conversation {conversation}",
            conversation = conversation
        ));
    }
    if crate::planning::plan_room::is_waiting(site) {
        r.fact(said!(
            "planRoomWaiting",
            "plan room open, waiting for its conversation"
        ));
    }
    let tally = crate::rules::preflight_needs::assess(site).tally();
    r.fact(said!(
        "preflight",
        "preflight: {count} open items, {gapped} with gaps",
        count = tally.items,
        gapped = tally.gapped
    ));
    if tally.gaps.is_empty() {
        r.fact(said!("preflightNoGaps", "gaps: none"));
    } else {
        r.fact(said!(
            "preflightGaps",
            "gaps: {gaps}",
            gaps = tally.gaps.join(", ")
        ));
    }
    receipt_lines(r, site, unusable);
    staged_counts(r, site)
}

/// The punch list's open, ticked and stopped boxes, or that it is missing.
pub(super) fn punch_counts(r: &mut Report, site: &Site, seen: &mut Seen) {
    let path = site.path("punch-list");
    if !path.as_ref().is_some_and(|p| p.holds_file()) {
        // A site that keeps shifts has no punch list between them: the last one is filed.
        let current = crate::project::state_dir::kind(site.workspace())
            == nightshift_domain::state_kind::StateKind::Current;
        if current
            && site.keeps_shifts()
            && nightshift_domain::layout::shifts(site.state()).is_empty()
        {
            r.fact(said!("noShift", "no shift on the site"));
            return;
        }
        r.broken(said!(
            "punchListMissing",
            "{file} is missing",
            file = path
                .as_deref()
                .and_then(|p| p.file_name())
                .map_or_default(|n| n.to_string_lossy().into_owned())
        ));
        return;
    }
    let text = path
        .as_deref()
        .map_or_default(crate::shift::punch_file::shown);
    seen.open = count_boxes(&text, ' ');
    seen.ticked = count_boxes(&text, 'x');
    let stopped = count_boxes(&text, '-');
    if stopped > 0 {
        r.fact(said!(
            "punchListStopped",
            "punch list open={open} ticked={ticked} stopped={stopped}",
            open = seen.open,
            ticked = seen.ticked,
            stopped = stopped
        ));
    } else {
        r.fact(said!(
            "punchList",
            "punch list open={open} ticked={ticked}",
            open = seen.open,
            ticked = seen.ticked
        ));
    }
}

/// The completion record, and the ticked items whose receipt has no text.
pub(super) fn receipt_lines(r: &mut Report, site: &Site, unusable: bool) {
    if !shift_records::receipts_enabled(site) {
        r.fact(said!(
            "receiptsOff",
            "completion record none; the owner disabled receipts"
        ));
        return;
    }
    r.fact(said!("receiptsOn", "completion record per-item receipt"));
    if unusable {
        return;
    }
    let missing = status::missing_model_text(site);
    if missing > 0 {
        r.fact(said!(
            "receiptsMissingCount",
            "receipts missing model text {count}",
            count = missing
        ));
        r.warn(said!(
            "receiptsMissing",
            "{count} ticked items have no receipt text; each item completes through its receipt file",
            count = missing
        ));
        r.act(
            Act::Confirm,
            said!(
                "receiptsMissing",
                "write the missing receipts under {path}/; Doctor does not rewrite the punch list",
                path = site.name("receipts")
            ),
        );
    }
}

/// The staged Hunt orders, drafting-table items and waiting plans, each told when there are any.
pub(super) fn staged_counts(r: &mut Report, site: &Site) -> (usize, usize, usize) {
    let orders = open_boxes_anywhere(&plain_or_read(site.path("work-orders")));
    if orders > 0 {
        r.fact(said!(
            "workOrders",
            "pending Hunt work orders={count}",
            count = orders
        ));
    }
    let waiting = crate::planning::drafts::waiting(site);
    let drafts = waiting.drafts;
    if drafts > 0 {
        r.fact(said!("drafts", "staged drafts={count}", count = drafts));
    }
    if waiting.ideas > 0 {
        r.fact(said!(
            "ideas",
            "staged ideas={count}",
            count = waiting.ideas
        ));
    }
    for (line, text) in crate::planning::drafts::strays(site) {
        r.fact(said!(
            "draftingStray",
            "{path} line {line} is no draft and no idea, so it stays there as it is: {text}",
            path = site.name("drafting-table"),
            line = line,
            text = text
        ));
    }
    let plans = status::plan_count(site);
    if plans > 0 {
        r.fact(said!(
            "plansWaiting",
            "plans waiting={count}",
            count = plans
        ));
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
            r.warn(said!(
                "inboxStray",
                "{path} line {line} is not a `- ` bullet, so Archive never files it: {text}",
                path = site.name(key),
                line = line,
                text = stray
            ));
            strays += 1;
        }
    }
    if strays > 0 {
        r.act(
            Act::Confirm,
            said!(
                "inboxStray",
                "rewrite each inbox entry Doctor names as one `- ` bullet, keeping its text; Doctor does not edit the inbox"
            ),
        );
    }
    let Some(log) = site.path("snag-log") else {
        return;
    };
    let filed = snags::filed(&log).unwrap_or_else(|e| {
        eprintln!("ns: the snags beside {} cannot be read: {e}", log.display());
        Vec::new()
    });
    for one in filed.iter().filter(|one| one.snag.is_open()) {
        let name = one.file.file_name().unwrap_or_default().to_string_lossy();
        r.fact(said!(
            "snagOpenFile",
            "{path} has no disposition, so Archive keeps it live: {text}",
            path = format!("{}/{name}", site.name("snags")),
            text = one.snag.title.as_str()
        ));
    }
    if let Some(text) = Some(&log)
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
    {
        for (line, first) in inbox::read(&text).open(REVIEW_DISPOSITIONS) {
            r.fact(said!(
                "snagOpen",
                "{path} line {line} has no disposition, so Archive keeps it live: {text}",
                path = site.name("snag-log"),
                line = line,
                text = first.replace('\r', "")
            ));
        }
    }
}
