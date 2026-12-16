//! Sizing a shift from the owner's own history: per-item working time and tokens from every ticked
//! item's receipt, as a median and a range, and for a planned number of items a total, a deadline
//! and a budget in the punch list's `Budget:` syntax. A receipt without a reading is missing, never
//! zero; every figure is an estimate, never a limit.

use std::fmt::Write as _;

use crate::receipt_cells::Cells;
use crate::session_words::{duration, scale};

/// The fewest readings an estimate is made from.
pub const MIN_READINGS: usize = 3;

/// One receipt's readings: working seconds and tokens, each when it was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub work: Option<i128>,
    pub tokens: Option<i128>,
}

impl Sample {
    /// The readings a receipt's usage cells give.
    #[must_use]
    pub fn of(c: &Cells) -> Self {
        let work = (c.time != "—" && c.work != 0).then_some(c.work);
        let measured = if c.measured.is_empty() {
            "11111"
        } else {
            &c.measured
        };
        let flag = |i: usize| measured.as_bytes().get(i).copied();
        let unmeasured = c.usage == "—"
            || c.usage == "off"
            || c.usage.contains("not attributable")
            || flag(0) == Some(b'0')
            || flag(3) == Some(b'0');
        let tokens = (!unmeasured).then(|| c.tokens[0] + c.tokens[3]);
        Self { work, tokens }
    }
}

/// `(count, median, min, max)` of the readings; the median of an even count is the mean of the
/// middle two, rounded down.
fn stats(mut v: Vec<i128>) -> (usize, i128, i128, i128) {
    v.sort_unstable();
    let n = v.len();
    if n == 0 {
        return (0, 0, 0, 0);
    }
    let median = if n % 2 == 1 {
        v[n / 2]
    } else {
        i128::midpoint(v[n / 2 - 1], v[n / 2])
    };
    (n, median, v[0], v[n - 1])
}

/// The middle one of the readings, 0 for none.
#[must_use]
pub fn median(readings: Vec<i128>) -> i128 {
    stats(readings).1
}

/// Whole minutes up, as the `Budget:` syntax writes them: `45m`, `1h 30m`.
#[must_use]
pub fn ceil_minutes(seconds: i128) -> String {
    let m = ((seconds + 59) / 60).max(1);
    if m < 60 {
        return format!("{m}m");
    }
    if m % 60 == 0 {
        format!("{}h", m / 60)
    } else {
        format!("{}h {}m", m / 60, m % 60)
    }
}

/// Tokens up to one decimal in the unit the `Budget:` syntax reads: `800k`, `1.3M`.
#[must_use]
pub fn ceil_tokens(n: i128) -> String {
    if n < 1_000_000 {
        return format!("{}k", ((n + 999) / 1000).max(1));
    }
    let t = (n + 99_999) / 100_000;
    if t % 10 == 0 {
        format!("{}M", t / 10)
    } else {
        format!("{}.{}M", t / 10, t % 10)
    }
}

fn missing(n: usize) -> String {
    if n == 0 {
        String::new()
    } else {
        format!(", {n} without a reading")
    }
}

/// The estimate, from `live` receipts then `archived` ones, for `items` more when given.
#[must_use]
pub fn report(samples: &[Sample], live: usize, archived: usize, items: Option<i128>) -> String {
    let total = live + archived;
    if total == 0 {
        return "estimate none: no ticked item has a receipt yet\n".to_owned();
    }
    let mut out = format!("estimate from {total} ticked items: {live} live, {archived} archived\n");
    let (tn, tmed, tmin, tmax) = stats(samples.iter().filter_map(|s| s.work).collect());
    let (kn, kmed, kmin, kmax) = stats(samples.iter().filter_map(|s| s.tokens).collect());
    let d = |v: i128| duration(&v.to_string());
    let s = |v: i128| scale(&v.to_string());
    let (time_ok, tokens_ok) = (tn >= MIN_READINGS, kn >= MIN_READINGS);
    if time_ok {
        put!(
            out,
            "time per item: median {} · range {} to {} · from {tn} items{}\n",
            d(tmed),
            d(tmin),
            d(tmax),
            missing(total - tn)
        );
    } else {
        put!(
            out,
            "time per item: too few readings ({tn} of at least {MIN_READINGS}){}\n",
            missing(total - tn)
        );
    }
    if tokens_ok {
        put!(
            out,
            "tokens per item: median {} · range {} to {} · from {kn} items{}\n",
            s(kmed),
            s(kmin),
            s(kmax),
            missing(total - kn)
        );
    } else {
        put!(
            out,
            "tokens per item: too few readings ({kn} of at least {MIN_READINGS}){}\n",
            missing(total - kn)
        );
    }
    let Some(items) = items else {
        return out;
    };
    if !time_ok && !tokens_ok {
        put!(out, "for {items} items: no estimate\n");
        return out;
    }
    let mut parts = Vec::new();
    if time_ok {
        parts.push(format!("time {} to {}", d(tmed * items), d(tmax * items)));
    }
    if tokens_ok {
        parts.push(format!("tokens {} to {}", s(kmed * items), s(kmax * items)));
    }
    put!(out, "for {items} items: {}\n", parts.join(" · "));
    if time_ok {
        put!(
            out,
            "suggested deadline: {} from the start\n",
            ceil_minutes(tmed * items * 5 / 4)
        );
    }
    let (mut soft, mut hard) = (Vec::new(), Vec::new());
    if time_ok {
        soft.push(ceil_minutes(tmed));
        hard.push(ceil_minutes(tmax));
    }
    if tokens_ok {
        soft.push(format!("{} tokens", ceil_tokens(kmed)));
        hard.push(format!("{} tokens", ceil_tokens(kmax)));
    }
    put!(
        out,
        "suggested budget: soft {}, hard {}\n",
        soft.join(" / "),
        hard.join(" / ")
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_round_up_in_the_budget_syntax() {
        assert_eq!(ceil_minutes(1), "1m");
        assert_eq!(ceil_minutes(3600), "1h");
        assert_eq!(ceil_minutes(5401), "1h 31m");
        assert_eq!(ceil_tokens(1), "1k");
        assert_eq!(ceil_tokens(1_250_000), "1.3M");
        assert_eq!(ceil_tokens(2_000_000), "2M");
    }

    #[test]
    fn the_median_of_an_even_count_is_the_mean_of_the_middle_two() {
        assert_eq!(stats(vec![4, 1, 3, 2]), (4, 2, 1, 4));
        assert_eq!(stats(vec![]), (0, 0, 0, 0));
    }
}
