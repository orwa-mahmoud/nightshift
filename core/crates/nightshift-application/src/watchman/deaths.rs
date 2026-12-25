//! When a shift's session dies the same way again and again, with no item finished in between,
//! the person is told once. The count lives beside the watchman's other runtime files so a
//! restarted watchman keeps it. A revival that takes does not clear it.

use std::fs;
use std::path::PathBuf;

use nightshift_domain::outage::{self, DEFAULT_TELL_AFTER_DEATHS};
use nightshift_domain::punch::{self, ItemState};
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::{punch_file, rules_loader, watch};

use super::watched::Watch;

/// What the watchman remembers of deaths of one cause. There is a file only while it counts one.
#[derive(Default)]
struct Count {
    n: i64,
    cause: String,
    told: bool,
    /// The last death's revival has not taken: later tries of it are the same death.
    open: bool,
    /// How many items were finished at the last death.
    ticked: usize,
}

/// A finished item since the last death starts the count again.
pub(super) fn item_finished(w: &Watch) {
    if read(w).is_some_and(|c| finished(w) > c.ticked) {
        forget(w);
    }
}

/// Whether this revival is another try of a death already counted.
pub(super) fn continuing(w: &Watch) -> bool {
    read(w).is_some_and(|c| c.open)
}

/// After a revival round: count a new death, keep the count when a revival takes, and tell once
/// when the same cause has died as many times as the rule says. A session that ended its turn
/// well, or finished an item before it died, starts the count again. A wait counts nothing.
pub(super) fn after_revival(w: &Watch, verdict: &str, revived: bool, continuing: bool) {
    let known = read(w);
    let ticked = finished(w);
    if revived && w.ended_well() || known.as_ref().is_some_and(|c| ticked > c.ticked) {
        forget(w);
        return;
    }
    let cause = cause_of(w, verdict);
    if is_wait(verdict, &cause) {
        if let Some(mut c) = known {
            c.open = !revived;
            write(w, &c);
        }
        return;
    }
    let mut c = known.unwrap_or_default();
    if !outage::is_same_cause(&c.cause, &cause) {
        c = Count {
            n: 1,
            cause,
            ..Count::default()
        };
    } else if !continuing {
        c.n += 1;
    }
    c.ticked = ticked;
    c.open = !revived;
    let after = tell_after(w);
    if after > 0 && c.n >= after && !c.told {
        tell(w, &c);
        c.told = true;
    }
    write(w, &c);
}

fn cause_of(w: &Watch, verdict: &str) -> String {
    if matches!(verdict, "limited" | "idle") {
        outage::USAGE_LIMIT.to_owned()
    } else {
        w.cause()
    }
}

/// A usage limit and a signed-out CLI are waits: the watchman stands by or asks again, and
/// neither is a death of the session. A network failure of a session that was brought back is a
/// death of that cause.
fn is_wait(verdict: &str, cause: &str) -> bool {
    matches!(verdict, "limited" | "idle")
        || cause == outage::USAGE_LIMIT
        || cause == outage::SIGNED_OUT
}

fn tell_after(w: &Watch) -> i64 {
    rules_loader::in_force(&w.site)
        .and_then(|r| r.get_in("recovery", "tellAfterDeaths"))
        .and_then(|v| v.parse().ok())
        .filter(|n| *n >= 0)
        .unwrap_or(DEFAULT_TELL_AFTER_DEATHS)
}

fn tell(w: &Watch, c: &Count) {
    let shift = w
        .site
        .selected_shift()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "the shift".into());
    let item = open_item(w);
    let message = format!(
        "the session of {shift} ended {} times in a row for the same reason: {}. No item was finished in between. Open item: {item}. The watchman keeps trying.",
        c.n, c.cause
    );
    watch::park_minute(&w.site, &message);
    if !w.notify.is_empty() {
        if let Some(wrong) = nightshift_infra::notify::ring(&w.notify, &message) {
            w.log(&format!("watchman: {wrong}"));
        }
    }
}

fn open_item(w: &Watch) -> String {
    w.path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|text| {
            punch::items(&text)
                .into_iter()
                .find(|i| i.state == ItemState::Open)
                .map(|i| i.label.trim_end_matches('.').to_owned())
        })
        .unwrap_or_else(|| "none".into())
}

fn finished(w: &Watch) -> usize {
    w.path("punch-list")
        .map(|p| punch_file::count(&p, 'x').unwrap_or(0) + punch_file::count(&p, '-').unwrap_or(0))
        .unwrap_or(0)
}

fn file(w: &Watch) -> Option<PathBuf> {
    w.path("session-deaths")
}

fn read(w: &Watch) -> Option<Count> {
    let text = file(w)
        .filter(|f| is_plain_file(f))
        .and_then(|f| fs::read_to_string(f).ok())?;
    let mut c = Count::default();
    for line in text.lines().map(|l| l.trim_end_matches('\r')) {
        if let Some(v) = line.strip_prefix("count=").and_then(|v| v.parse().ok()) {
            c.n = v;
        } else if let Some(v) = line.strip_prefix("cause=") {
            v.clone_into(&mut c.cause);
        } else if let Some(v) = line.strip_prefix("told=") {
            c.told = v == "1";
        } else if let Some(v) = line.strip_prefix("open=") {
            c.open = v == "1";
        } else if let Some(v) = line.strip_prefix("ticked=").and_then(|v| v.parse().ok()) {
            c.ticked = v;
        }
    }
    Some(c)
}

fn forget(w: &Watch) {
    if let Some(path) = file(w).filter(|f| is_plain_file(f)) {
        if let Err(e) = fs::remove_file(&path) {
            eprintln!("nightshift: {} was not removed: {e}", path.display());
        }
    }
}

fn write(w: &Watch, c: &Count) {
    let Some(path) = file(w) else {
        return;
    };
    if let Some(dir) = path.parent() {
        if let Err(e) = fs::create_dir_all(dir) {
            eprintln!("nightshift: {} was not created: {e}", dir.display());
            return;
        }
    }
    let told = i32::from(c.told);
    let open = i32::from(c.open);
    if let Err(e) = nightshift_infra::write::replace(
        &path,
        &format!(
            "count={}\ncause={}\ntold={told}\nopen={open}\nticked={}\n",
            c.n, c.cause, c.ticked
        ),
    ) {
        eprintln!("nightshift: {} was not written: {e}", path.display());
    }
}
