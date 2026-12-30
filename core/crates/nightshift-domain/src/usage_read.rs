//! Readings out of what each host keeps: a Claude Code transcript, a Codex rollout's token count,
//! a Cursor stop payload. A bounded scan for named fields on a line, not a JSON parser, so a line
//! of an unexpected shape yields nothing rather than a guess.

/// The model Claude Code names on a reply it wrote itself, which no model gave.
pub const STAND_IN_MODEL: &str = "<synthetic>";

/// `model` when a host record names one; empty when it stands for none.
#[must_use]
pub fn known_model(model: &str) -> &str {
    if matches!(model, "" | "-" | "unknown" | STAND_IN_MODEL) {
        ""
    } else {
        model
    }
}

/// The digits after `"key":` on `line`, or `None`.
fn num(line: &str, key: &str) -> Option<i64> {
    let at = line.find(&format!("\"{key}\":"))?;
    let digits: String = line[at + key.len() + 3..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    if digits.is_empty() {
        return None;
    }
    Some(digits.parse().unwrap_or(i64::MAX))
}

/// The string after `"key":"` on `line`, up to its closing quote; empty when absent.
fn text<'a>(line: &'a str, key: &str) -> &'a str {
    let Some(at) = line.find(&format!("\"{key}\":\"")) else {
        return "";
    };
    let rest = &line[at + key.len() + 4..];
    rest.find('"').map_or("", |stop| &rest[..stop])
}

/// The reported dimensions, `dim=value` joined by commas.
fn joined(pairs: &[(&str, Option<i64>)]) -> String {
    pairs
        .iter()
        .filter_map(|(k, v)| v.map(|v| format!("{k}={v}")))
        .collect::<Vec<_>>()
        .join(",")
}

/// The response a closed usage line belongs to: its request id, else its id; `None` for any
/// other line.
fn response_id(line: &str) -> Option<&str> {
    // The stand-in Claude Code writes for a refused request is no reply of a model.
    if !line.contains("\"usage\"") || !line.ends_with('}') || text(line, "model") == STAND_IN_MODEL
    {
        return None;
    }
    let id = match text(line, "requestId") {
        "" => text(line, "id"),
        id => id,
    };
    (!id.is_empty()).then_some(id)
}

/// One reading of the lines a Claude Code transcript gained since the last read:
/// `fields\toffset\tmodel\tresponses\tlast-identity`. A response is counted once whatever number
/// of lines repeat its usage, and the response the last read ended inside (`carry`) is not
/// counted again. A line that is not closed by `}` counts for nothing.
#[must_use]
pub fn claude(
    appended: impl IntoIterator<Item = impl AsRef<str>>,
    size: &str,
    carry: &str,
) -> String {
    let mut seen = std::collections::HashSet::new();
    let (mut changed, mut responses) = (false, 0_i64);
    let (mut last, mut model) = (String::new(), String::new());
    let mut sums = [0_i64; 5];
    let keys = [
        "input_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
        "output_tokens",
        "thinking_tokens",
    ];
    for line in appended {
        let line = line.as_ref();
        let Some(id) = response_id(line) else {
            continue;
        };
        if !carry.is_empty() && id == carry && !changed {
            continue;
        }
        if id != carry {
            changed = true;
        }
        if !seen.insert(id.to_owned()) {
            continue;
        }
        id.clone_into(&mut last);
        responses += 1;
        let named = text(line, "model");
        if !named.is_empty() {
            named.clone_into(&mut model);
        }
        for (sum, key) in sums.iter_mut().zip(keys) {
            *sum += num(line, key).unwrap_or(0);
        }
    }
    let last = if last.is_empty() {
        carry
    } else {
        last.as_str()
    };
    format!(
        "input={},cache_write={},cache_read={},output={},reasoning={}\t{size}\t{model}\t{responses}\t{last}",
        sums[0], sums[1], sums[2], sums[3], sums[4]
    )
}

/// One reading from a Codex rollout's token-count line and the line naming the model before it:
/// `fields\t0\tmodel\t0`, the cached part taken out of input. `None` when no line carries a total.
#[must_use]
pub fn codex(lines: &str) -> Option<String> {
    let (mut found, mut lastmodel, mut model) = (false, "", "");
    let (mut input, mut output, mut cache_read, mut cache_write, mut reason) =
        (None, None, None, None, None);
    for line in lines.split_terminator('\n') {
        let named = text(line, "model");
        if !named.is_empty() {
            lastmodel = named;
        }
        let Some(at) = line.find("\"total_token_usage\"") else {
            continue;
        };
        let block = &line[at..];
        input = num(block, "input_tokens");
        output = num(block, "output_tokens");
        if input.is_none() || output.is_none() {
            continue;
        }
        cache_read = num(block, "cached_input_tokens");
        cache_write = num(block, "cache_write_input_tokens");
        reason = num(block, "reasoning_output_tokens");
        model = lastmodel;
        found = true;
    }
    if !found {
        return None;
    }
    let mut input = input.unwrap_or(-1);
    if let Some(cached) = cache_read.filter(|c| *c <= input) {
        input -= cached;
    }
    let pairs = [
        ("input", Some(input)),
        ("cache_write", cache_write),
        ("cache_read", cache_read),
        ("output", Some(output.unwrap_or(-1))),
        ("reasoning", reason),
    ];
    Some(format!("{}\t0\t{model}\t0", joined(&pairs)))
}

/// One reading from a Cursor stop payload: `fields\t0\tmodel\tgeneration`. `None` when the payload
/// carries no figures, which is no measurement rather than zero.
#[must_use]
pub fn cursor(payload: &str) -> Option<String> {
    let mut found = false;
    let (mut input, mut output, mut cache_read, mut cache_write) = (None, None, None, None);
    let (mut model, mut generation) = ("", "");
    for line in payload.split_terminator('\n') {
        input = num(line, "input_tokens");
        output = num(line, "output_tokens");
        if input.is_none() && output.is_none() {
            continue;
        }
        cache_read = num(line, "cache_read_tokens");
        cache_write = num(line, "cache_write_tokens");
        model = text(line, "model");
        generation = text(line, "generation_id");
        found = true;
    }
    if !found {
        return None;
    }
    let pairs = [
        ("input", input),
        ("cache_write", cache_write),
        ("cache_read", cache_read),
        ("output", output),
    ];
    let fields: Vec<String> = pairs
        .iter()
        .filter_map(|(k, v)| v.map(|v| format!("{k}={v}")))
        .collect();
    let generation = if generation.is_empty() {
        "0"
    } else {
        generation
    };
    Some(format!("{}\t0\t{model}\t{generation}", fields.join(",")))
}
