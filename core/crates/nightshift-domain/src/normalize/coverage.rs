//! A coverage summary in Istanbul's JSON shape: each file's lines, statements, functions and
//! branches as rows.

use super::{cl, counted, field, or, row, Map, Stream, Value, NULL};

/// A percentage's basis points, `-1` with nothing to measure.
pub(super) fn basis(c: f64, t: f64) -> f64 {
    if t <= 0.0 {
        -1.0
    } else {
        ((c * 20000.0 + t) / (2.0 * t)).floor()
    }
}

pub(super) fn percent(c: f64, t: f64) -> String {
    let b = basis(c, t);
    if b < 0.0 {
        return "unmeasured".to_owned();
    }
    format!("{}.{:02}%", (b / 100.0).floor(), b.rem_euclid(100.0))
}

pub(super) fn band(c: f64, t: f64) -> &'static str {
    let b = basis(c, t);
    if b < 0.0 {
        "info"
    } else if b < 5000.0 {
        "error"
    } else if b < 8000.0 {
        "warning"
    } else {
        "note"
    }
}

pub(super) fn whole(o: &Value, key: &str) -> Result<f64, String> {
    Ok(match or(field(o, key)?, &NULL) {
        Value::Number(n) => n.as_f64().unwrap_or(0.0).floor(),
        _ => 0.0,
    })
}

pub(super) fn coverage(doc: &Value) -> Result<Stream, String> {
    let Value::Object(report) = doc else {
        return Err("the report is not a JSON object".to_owned());
    };
    let total = report.get("total");
    if !total.is_some_and(|totals| totals.as_object().is_some_and(|o| o.contains_key("lines"))) {
        return Err("the report has no total.lines block".to_owned());
    }
    let totals = total.unwrap_or(&NULL);
    let get = |block: &str| field(totals, block).map(|part| part.unwrap_or(&NULL));
    let (lines, statements, functions, branches) = (
        get("lines")?,
        get("statements")?,
        get("functions")?,
        get("branches")?,
    );
    let mut files: Vec<&String> = report.keys().filter(|name| *name != "total").collect();
    files.sort();
    let pct = |part: &Value| -> Result<String, String> {
        Ok(percent(whole(part, "covered")?, whole(part, "total")?))
    };
    let headline = format!(
        "coverage: lines {}, statements {}, functions {}, branches {} across {}",
        pct(lines)?,
        pct(statements)?,
        pct(functions)?,
        pct(branches)?,
        counted(u32::try_from(files.len()).unwrap_or(u32::MAX), "file")
    );
    let counts = vec![
        ("branchesCovered".into(), whole(branches, "covered")?),
        ("branchesTotal".into(), whole(branches, "total")?),
        ("functionsCovered".into(), whole(functions, "covered")?),
        ("functionsTotal".into(), whole(functions, "total")?),
        ("linesCovered".into(), whole(lines, "covered")?),
        ("linesTotal".into(), whole(lines, "total")?),
        ("statementsCovered".into(), whole(statements, "covered")?),
        ("statementsTotal".into(), whole(statements, "total")?),
    ];
    let mut rows = Vec::new();
    for name in &files {
        let entry = &report[*name];
        let empty = Value::Object(Map::new());
        let block = or(field(entry, "lines")?, &empty);
        let (covered, total) = (whole(block, "covered")?, whole(block, "total")?);
        rows.push(row(
            band(covered, total),
            cl(Some(&Value::String((*name).clone()))),
            0.0,
            "lines".to_owned(),
            format!(
                "{covered}/{total} lines covered ({})",
                percent(covered, total)
            ),
        ));
    }
    Ok(Stream {
        headline,
        counts,
        files: f64::from(u32::try_from(files.len()).unwrap_or(u32::MAX)),
        rows,
    })
}
