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

/// The runtime file that holds the count.
const FILE: &str = ".session-deaths";

/// What the watchman remembers of deaths of one cause.
#[derive(Default)]
struct Count {
    n: i64,
    cause: String,
    told: bool,
    /// The last death's revival has not taken: later tries of it are the same death.
    open: bool,
    ticked: usize,
}

/// A finished item since the last look starts the count again.
pub(super) fn item_finished(w: &Watch) {
    let mut c = read(w);
    let now = finished(w);
    if c.ticked == 0 && c.n == 0 && c.cause.is_empty() && !c.open && !c.told {
        c.ticked = now;
        write(w, &c);
        return;
    }
    if now > c.ticked {
        c.n = 0;
        c.cause.clear();
        c.told = false;
        c.open = false;
    }
    c.ticked = now;
    write(w, &c);
}

/// Whether this revival is another try of a death already counted.
pub(super) fn continuing(w: &Watch) -> bool {
    read(w).open
}

/// After a revival round: count a new death, keep the count when a revival takes, and tell once
/// when the same cause has died as many times as the rule says. A tick during the revival starts
/// the count again after this death is counted.
pub(super) fn after_revival(w: &Watch, verdict: &str, revived: bool, continuing: bool) {
    let cause = cause_of(w, verdict);
    let mut c = read(w);
    if is_wait(verdict, &cause) {
        c.open = !revived;
        c.ticked = finished(w);
        write(w, &c);
        return;
    }
    if !continuing {
        if c.cause.is_empty() || outage::is_same_cause(&c.cause, &cause) {
            c.n += 1;
        } else {
            c.n = 1;
            c.told = false;
        }
        c.cause = cause;
    } else if !c.cause.is_empty() && !outage::is_same_cause(&c.cause, &cause) {
        c.n = 1;
        c.told = false;
        c.cause = cause;
    }
    let now = finished(w);
    if now > c.ticked {
        c.n = 0;
        c.cause.clear();
        c.told = false;
    }
    c.ticked = now;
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
        .unwrap_or_else(|| "this shift".into());
    let item = open_item(w);
    let message = format!(
        "shift {shift} died {} times in a row: {}. Open item: {item}. The watchman keeps trying.",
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
                .map(|i| i.to_string())
        })
        .unwrap_or_else(|| "none".into())
}

fn finished(w: &Watch) -> usize {
    w.path("punch-list")
        .map(|p| punch_file::count(&p, 'x').unwrap_or(0) + punch_file::count(&p, '-').unwrap_or(0))
        .unwrap_or(0)
}

fn file(w: &Watch) -> Option<PathBuf> {
    w.path("watch-reason").map(|p| p.with_file_name(FILE))
}

fn read(w: &Watch) -> Count {
    let mut c = Count::default();
    let Some(text) = file(w)
        .filter(|f| is_plain_file(f))
        .and_then(|f| fs::read_to_string(f).ok())
    else {
        return c;
    };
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
    c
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
