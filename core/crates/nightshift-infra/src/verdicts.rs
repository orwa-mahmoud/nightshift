//! A preflight's verdicts, one per line: `ok`, `warn` or `refuse` with a topic and its detail,
//! each warning and refusal followed by what it means and the repairs the explanations table
//! carries for its topic.

/// What each verdict topic means and what to do about it, shared with the PowerShell runtime.
const EXPLAIN: &str = include_str!("../../../../plugins/nightshift/lib/preflight-explain.txt");

/// The `kind` lines (`explain` or `repair`) the table carries for `topic`, in file order.
#[must_use]
pub fn lines(kind: &str, topic: &str) -> Vec<&'static str> {
    EXPLAIN
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 3 && f[0] == kind && f[1] == topic).then(|| f[2])
        })
        .filter(|t| !t.is_empty())
        .collect()
}

/// The topic of a verdict: its first word.
#[must_use]
pub fn topic(verdict: &str) -> &str {
    verdict.split(' ').next().unwrap_or(verdict)
}

/// The verdicts printed so far, and whether any refused.
#[derive(Debug, Default)]
pub struct Verdicts {
    pub refused: bool,
}

impl Verdicts {
    fn explain(verdict: &str) {
        let t = topic(verdict);
        for line in lines("explain", t) {
            println!("explain {t} {line}");
        }
        for line in lines("repair", t) {
            println!("repair {line}");
        }
    }

    /// A resolved fact.
    pub fn ok(&self, verdict: &str) {
        println!("ok {verdict}");
    }

    /// Arm anyway, but say this to the owner.
    pub fn warn(&self, verdict: &str) {
        println!("warn {verdict}");
        Self::explain(verdict);
    }

    /// Do not arm.
    pub fn refuse(&mut self, verdict: &str) {
        self.refused = true;
        println!("refuse {verdict}");
        Self::explain(verdict);
    }

    /// The exact repair for the refusal above it.
    pub fn repair(&self, text: &str) {
        println!("repair {text}");
    }
}
