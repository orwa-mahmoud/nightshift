//! An item's budget: `soft 45m / 2M tokens, hard 1h 30m`, a soft and a hard limit, each in working
//! time, tokens, or both.

use std::fmt;

use crate::punch;
use crate::words::is_space;

/// An item's own line that says how much it may use.
pub const LINE_NAME: &str = "Budget";

/// One limit: seconds of working time and tokens, either unset.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limit {
    pub seconds: Option<u64>,
    pub tokens: Option<u64>,
}

/// A parsed budget.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Budget {
    pub soft: Limit,
    pub hard: Limit,
}

/// What a budget has to look like, for who wrote one that does not parse.
pub const SHAPE: &str =
    "A budget is written as \"soft 30m, hard 45m\", with tokens as \"hard 45m / 2M tokens\".";

/// Why a budget did not parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetError {
    /// No text at all.
    Empty,
    /// Text that is not a budget.
    Invalid,
}

impl fmt::Display for BudgetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("A budget line is empty."),
            Self::Invalid => f.write_str(SHAPE),
        }
    }
}

impl std::error::Error for BudgetError {}

/// `1h 30m 10s` as seconds; every part a number and one of h, m or s; more than zero.
fn seconds(text: &str) -> Option<u64> {
    let mut total: u64 = 0;
    for part in text.split(is_space).filter(|p| !p.is_empty()) {
        let (number, unit) = part.split_at_checked(part.len().checked_sub(1)?)?;
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let value: u64 = number.parse().ok()?;
        let scale = match unit {
            "h" => 3600,
            "m" => 60,
            "s" => 1,
            _ => return None,
        };
        total = total.checked_add(value.checked_mul(scale)?)?;
    }
    (total > 0).then_some(total)
}

/// `2M tokens`, `150k token`, `1.5b tokens`, `900 tokens` as a whole number of tokens, more than zero.
fn tokens(text: &str) -> Option<u64> {
    let amount = text
        .strip_suffix("tokens")
        .or_else(|| text.strip_suffix("token"))?;
    if !amount.ends_with(is_space) {
        return None;
    }
    let amount = amount.trim_end_matches(is_space);
    let (number, scale) = match amount.chars().last()? {
        'k' | 'K' => (&amount[..amount.len() - 1], 1_000.0),
        'm' | 'M' => (&amount[..amount.len() - 1], 1_000_000.0),
        'b' | 'B' => (&amount[..amount.len() - 1], 1_000_000_000.0),
        _ => (amount, 1.0),
    };
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let digits = |s: &str| crate::words::is_digits(s);
    if !digits(whole) || (number.contains('.') && !digits(fraction)) {
        return None;
    }
    let value: f64 = number.parse().ok()?;
    // Whole tokens, as awk's int() takes them from the floating product.
    let count: u64 = format!("{:.0}", (value * scale).trunc()).parse().ok()?;
    (count > 0).then_some(count)
}

/// Read a budget.
///
/// # Errors
/// Empty text, or text that is not a soft and/or hard limit each named once.
pub fn parse(text: &str) -> Result<Budget, BudgetError> {
    let text = text.trim_matches(is_space);
    if text.is_empty() {
        return Err(BudgetError::Empty);
    }
    let mut budget = Budget::default();
    let [soft, hard] = clauses(text)?;
    for (limit, said) in [(&mut budget.soft, soft), (&mut budget.hard, hard)] {
        if let Some(said) = said {
            read_limit(limit, said)?;
        }
    }
    Ok(budget)
}

/// What the `soft` and the `hard` clause of `text` say after their names, each named at most once.
pub(crate) fn clauses(text: &str) -> Result<[Option<&str>; 2], BudgetError> {
    let mut out = [None, None];
    for clause in text.split(',') {
        let (level, rest) = clause_level(clause.trim_matches(is_space))?;
        if !rest.starts_with(is_space) || out[level].replace(rest).is_some() {
            return Err(BudgetError::Invalid);
        }
    }
    Ok(out)
}

/// The open items of a punch list whose own `Budget:` line does not read, each with what it says.
/// Such an item works with no limit.
#[must_use]
pub fn unread(punch_list: &str) -> Vec<(String, String)> {
    punch::items(punch_list)
        .into_iter()
        .enumerate()
        .filter(|(nth, item)| punch::item_is_open_work(punch_list, *nth, item))
        .map(|(_, item)| item)
        .map(|item| {
            let said = punch::item_budget(punch_list, &item.label);
            (item.label, said)
        })
        .filter(|(_, said)| parse(said) == Err(BudgetError::Invalid))
        .collect()
}

/// A clause's level, `0` soft and `1` hard, and the text after its name.
fn clause_level(clause: &str) -> Result<(usize, &str), BudgetError> {
    if let Some(rest) = clause.strip_prefix("soft") {
        Ok((0, rest))
    } else if let Some(rest) = clause.strip_prefix("hard") {
        Ok((1, rest))
    } else {
        Err(BudgetError::Invalid)
    }
}

/// A clause's `/`-separated amounts into `limit`: tokens or a time, each named once.
fn read_limit(limit: &mut Limit, rest: &str) -> Result<(), BudgetError> {
    for part in rest.split('/') {
        let part = part.trim_matches(is_space);
        let taken = if part.ends_with("token") || part.ends_with("tokens") {
            limit
                .tokens
                .replace(tokens(part).ok_or(BudgetError::Invalid)?)
        } else {
            limit
                .seconds
                .replace(seconds(part).ok_or(BudgetError::Invalid)?)
        };
        if taken.is_some() {
            return Err(BudgetError::Invalid);
        }
    }
    Ok(())
}

/// Seconds as `1h 30m 10s`, leaving out a unit that is zero.
fn time_words(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let rest = seconds % 60;
    let mut parts = Vec::new();
    if hours > 0 {
        parts.push(format!("{hours}h"));
    }
    if minutes > 0 {
        parts.push(format!("{minutes}m"));
    }
    if rest > 0 || parts.is_empty() {
        parts.push(format!("{rest}s"));
    }
    parts.join(" ")
}

/// Tokens as `2M tokens` when that reads back as the same count, else the count itself.
fn token_words(tokens: u64) -> String {
    for (scale, suffix) in [(1_000_000_000, "B"), (1_000_000, "M"), (1_000, "k")] {
        if tokens >= scale && tokens.is_multiple_of(scale) {
            let compact = format!("{}{suffix} tokens", tokens / scale);
            if self::tokens(&compact) == Some(tokens) {
                return compact;
            }
        }
    }
    format!("{tokens} tokens")
}

/// One limit as its clause says it: time, then tokens, either left out.
fn limit_words(limit: Limit) -> String {
    match (limit.seconds, limit.tokens) {
        (Some(seconds), Some(tokens)) => {
            format!("{} / {}", time_words(seconds), token_words(tokens))
        }
        (Some(seconds), None) => time_words(seconds),
        (None, Some(tokens)) => token_words(tokens),
        (None, None) => String::new(),
    }
}

impl Budget {
    /// The four limits as the shell prints them: soft time, soft tokens, hard time, hard tokens,
    /// `-` for unset.
    #[must_use]
    pub fn line(&self) -> String {
        let show = |v: Option<u64>| v.map_or_else(|| "-".to_owned(), |n| n.to_string());
        format!(
            "{} {} {} {}",
            show(self.soft.seconds),
            show(self.soft.tokens),
            show(self.hard.seconds),
            show(self.hard.tokens)
        )
    }

    /// The budget as an item's `Budget:` line holds it: `soft 45m / 2M tokens, hard 1h 30m`.
    #[must_use]
    pub fn words(&self) -> String {
        let soft = limit_words(self.soft);
        let hard = limit_words(self.hard);
        match (soft.is_empty(), hard.is_empty()) {
            (false, false) => format!("soft {soft}, hard {hard}"),
            (false, true) => format!("soft {soft}"),
            (true, false) => format!("hard {hard}"),
            (true, true) => String::new(),
        }
    }

    /// These limits, where they can be written: each above zero, and no soft limit above its hard
    /// one in the same unit.
    ///
    /// # Errors
    /// A sentence that names what is wrong.
    pub fn checked(self) -> Result<Self, String> {
        let zero = |limit: Limit| limit.seconds == Some(0) || limit.tokens == Some(0);
        if zero(self.soft) || zero(self.hard) {
            return Err(
                "A limit of zero is no limit: leave it empty, or give a time or a token count above zero."
                    .to_owned(),
            );
        }
        if self
            .soft
            .seconds
            .zip(self.hard.seconds)
            .is_some_and(|(soft, hard)| soft > hard)
        {
            return Err("The soft time limit is above the hard one.".to_owned());
        }
        if self
            .soft
            .tokens
            .zip(self.hard.tokens)
            .is_some_and(|(soft, hard)| soft > hard)
        {
            return Err("The soft token limit is above the hard one.".to_owned());
        }
        if self.words().is_empty() {
            return Err("A budget needs a soft or a hard limit.".to_owned());
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_read_as_limits() {
        assert_eq!(
            parse("soft 45m / 2M tokens, hard 1h 30m").map(|b| b.line()),
            Ok("2700 2000000 5400 -".into())
        );
        assert_eq!(
            parse("hard 1.5k tokens").map(|b| b.line()),
            Ok("- - - 1500".into())
        );
        assert_eq!(parse("  "), Err(BudgetError::Empty));
        assert_eq!(parse("soft 1h, soft 2h"), Err(BudgetError::Invalid));
        assert_eq!(parse("soft 0m"), Err(BudgetError::Invalid));
        assert_eq!(parse("medium 1h"), Err(BudgetError::Invalid));
        assert_eq!(parse("soft 2小时"), Err(BudgetError::Invalid));
    }

    #[test]
    fn a_budget_written_from_its_limits_reads_back_the_same() {
        for budget in [
            parse("soft 45m / 2M tokens, hard 1h 30m").expect("reads"),
            Budget {
                soft: Limit {
                    seconds: Some(91),
                    tokens: Some(1501),
                },
                hard: Limit {
                    seconds: Some(3661),
                    tokens: Some(1),
                },
            },
            Budget {
                soft: Limit {
                    seconds: None,
                    tokens: Some(1500),
                },
                hard: Limit {
                    seconds: Some(45),
                    tokens: None,
                },
            },
        ] {
            assert_eq!(
                parse(&budget.words()).as_ref(),
                Ok(&budget),
                "{}",
                budget.words()
            );
        }
        assert_eq!(
            parse("soft 45m / 2M tokens, hard 1h 30m")
                .expect("reads")
                .words(),
            "soft 45m / 2M tokens, hard 1h 30m"
        );
    }

    #[test]
    fn a_limit_of_zero_or_a_soft_limit_above_its_hard_one_is_refused() {
        let zero = Budget {
            soft: Limit {
                seconds: Some(0),
                tokens: None,
            },
            hard: Limit::default(),
        };
        assert!(zero.checked().unwrap_err().contains("zero"));
        let above = Budget {
            soft: Limit {
                seconds: Some(3600),
                tokens: Some(2_000_000),
            },
            hard: Limit {
                seconds: Some(1800),
                tokens: Some(1_000_000),
            },
        };
        assert!(above.checked().unwrap_err().contains("above"));
        assert!(parse("soft 30m, hard 45m")
            .expect("reads")
            .checked()
            .is_ok());
    }
}
