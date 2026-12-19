//! Names `ns` no longer takes. A call that uses one is a usage error of one line that gives the
//! current name, and nothing runs.

/// The exit status of a call that uses a name `ns` no longer takes.
pub const USAGE: u8 = 2;

/// Each verb `ns` no longer takes, and the current one.
const VERBS: [(&str, &str); 4] = [
    ("attempts", "competition"),
    ("start-helper", "start-agent"),
    ("start-run", "start-shift"),
    ("workers", "agents"),
];

/// Each flag no verb takes any more, and the current one.
const FLAGS: [(&str, &str); 2] = [("--from-run", "--from-shift"), ("--run", "--shift")];

/// Each flag one verb no longer takes, and the current one: `(verb, old, now)`.
const VERB_FLAGS: [(&str, &str, &str); 5] = [
    ("agents", "--worker", "--builder"),
    ("competition", "--lane", "--candidate"),
    ("competition", "--take", "--candidate"),
    ("start-agent", "--attempt", "--candidate"),
    ("start-agent", "--worker", "--custom"),
];

/// The line for a call of `verb` with `args` that uses a name `ns` no longer takes; `None` for any
/// other call. What follows `--` belongs to the host's own command line.
pub fn line(verb: &str, args: &[String]) -> Option<String> {
    if let Some((old, now)) = VERBS.iter().find(|(old, _)| *old == verb) {
        return Some(format!(
            "ns: {old} is now {now}: run ns {now}, whose usage ns {now} --help prints"
        ));
    }
    args.iter().take_while(|a| *a != "--").find_map(|arg| {
        let now = VERB_FLAGS
            .iter()
            .find(|(on, old, _)| *on == verb && old == arg)
            .map(|(_, _, now)| now)
            .or_else(|| FLAGS.iter().find(|(old, _)| old == arg).map(|(_, now)| now))?;
        Some(format!("ns {verb}: {arg} is now {now}"))
    })
}

#[cfg(test)]
mod tests {
    use super::line;

    fn said(call: &[&str]) -> Option<String> {
        let args: Vec<String> = call[1..].iter().map(|a| (*a).to_owned()).collect();
        line(call[0], &args)
    }

    #[test]
    fn a_name_no_longer_taken_is_answered_with_the_current_one() {
        for (call, now) in [
            (&["start-run", "--plan", "night"][..], "start-shift"),
            (&["status", "--run", "night"], "--shift"),
            (&["plan-new", "--from-run", "night"], "--from-shift"),
            (&["competition", "judge", "--take", "2"], "--candidate"),
            (&["start-agent", "--worker", "local"], "--custom"),
        ] {
            assert!(said(call).is_some_and(|l| l.contains(now)), "{call:?}");
        }
    }

    #[test]
    fn current_names_and_a_hosts_own_flags_pass() {
        assert_eq!(said(&["start-shift", "--plan", "night"]), None);
        assert_eq!(
            said(&["start-agent", "--item", "ab12", "--", "--run", "--worker"]),
            None
        );
    }
}
