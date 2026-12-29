//! An item's budget: `soft 45m / 2M tokens, hard 1h 30m`, a soft and a hard limit, each in working
//! time, tokens, or both.

use crate::punch::{self, ItemState};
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
        .filter(|item| item.state == ItemState::Open)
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
}
