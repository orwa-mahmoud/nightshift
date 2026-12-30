//! eslint's JSON report: each message as a row.

use super::{as_number, cl, counted, field, number_text, or, row, BTreeSet, Stream, Value, NULL};

/// An eslint message's severity number, `-1` when it names none.
pub(super) fn eslint_severity(m: &Value) -> Result<f64, String> {
    Ok(match field(m, "severity")? {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(-1.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(-1.0),
        _ => -1.0,
    })
}

/// An eslint message's line, `0` when it names none.
pub(super) fn eslint_line(m: &Value) -> Result<f64, String> {
    Ok(match or(field(m, "line")?, &NULL) {
        Value::Null => 0.0,
        v => as_number(&number_text(v)),
    })
}

pub(super) fn eslint(doc: &Value) -> Result<Stream, String> {
    let Value::Array(files) = doc else {
        return Err("the report is not a JSON array".to_owned());
    };
    let ok = files.iter().all(|f| {
        f.as_object()
            .and_then(|o| o.get("messages"))
            .is_some_and(Value::is_array)
    });
    if !ok {
        return Err("the report is not eslint file results".to_owned());
    }
    let (mut errors, mut warnings, mut paths) = (0u32, 0u32, BTreeSet::new());
    let mut rows = Vec::new();
    for f in files {
        let messages = f["messages"].as_array().map_or(&[][..], Vec::as_slice);
        if !messages.is_empty() {
            paths.insert(cl(f.get("filePath")));
        }
        for m in messages {
            let n = eslint_severity(m)?;
            let severity = if (n - 2.0).abs() < f64::EPSILON {
                errors += 1;
                "error"
            } else if (n - 1.0).abs() < f64::EPSILON {
                warnings += 1;
                "warning"
            } else {
                "note"
            };
            rows.push(row(
                severity,
                cl(f.get("filePath")),
                eslint_line(m)?,
                cl(field(m, "ruleId")?),
                cl(field(m, "message")?),
            ));
        }
    }
    let n = u32::try_from(paths.len()).unwrap_or(u32::MAX);
    Ok(Stream {
        headline: format!(
            "eslint: {}, {} in {}",
            counted(errors, "error"),
            counted(warnings, "warning"),
            counted(n, "file")
        ),
        counts: vec![
            ("errors".into(), f64::from(errors)),
            ("warnings".into(), f64::from(warnings)),
        ],
        files: f64::from(n),
        rows,
    })
}
