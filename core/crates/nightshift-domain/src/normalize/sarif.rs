//! A SARIF log: each result of each analysis as a row.

use super::{
    as_number, cl, counted, field, number_text, or, row, BTreeSet, Stream, Value, JSON, NULL,
};

/// jq's `.[]`: an array's elements, an object's values, nothing for null; anything else stops.
pub(super) fn each(v: &Value) -> Result<Vec<&Value>, String> {
    match v {
        Value::Array(a) => Ok(a.iter().collect()),
        Value::Object(o) => Ok(o.values().collect()),
        Value::Null => Ok(Vec::new()),
        _ => Err(JSON.to_owned()),
    }
}

pub(super) fn level(r: &Value) -> Result<&'static str, String> {
    let warning = Value::String("warning".into());
    Ok(match or(field(r, "level")?, &warning).as_str() {
        Some("error") => "error",
        Some("warning") => "warning",
        _ => "note",
    })
}

pub(super) fn first_location(r: &Value) -> Result<Option<&Value>, String> {
    match field(r, "locations")? {
        None | Some(Value::Null | Value::Bool(false)) => Ok(None),
        Some(Value::Array(a)) => Ok(a.first()),
        Some(_) => Err(JSON.to_owned()),
    }
}

pub(super) fn path<'v>(v: &'v Value, keys: &[&str]) -> Result<Option<&'v Value>, String> {
    let mut cur = Some(v);
    for k in keys {
        cur = match cur {
            Some(x) => field(x, k)?,
            None => None,
        };
    }
    Ok(cur)
}

pub(super) fn sarif(doc: &Value) -> Result<Stream, String> {
    let Value::Object(report) = doc else {
        return Err("the report is not a JSON object".to_owned());
    };
    let Some(Value::Array(runs)) = report.get("runs") else {
        return Err("the report has no runs array".to_owned());
    };
    if let Some(version) = report.get("version") {
        if !cl(Some(version)).starts_with("2.1") {
            return Err("the report is not SARIF 2.1".to_owned());
        }
    }
    let empty = Value::Array(Vec::new());
    let mut results = Vec::new();
    for run in runs {
        results.extend(each(or(field(run, "results")?, &empty))?);
    }
    let (mut errors, mut warnings, mut notes, mut uris, mut rows) =
        (0u32, 0u32, 0u32, BTreeSet::new(), Vec::new());
    for res in &results {
        let lvl = level(res)?;
        match lvl {
            "error" => errors += 1,
            "warning" => warnings += 1,
            _ => notes += 1,
        }
        let loc = first_location(res)?;
        let dash = Value::String("-".into());
        let uri = match loc {
            None => dash.clone(),
            Some(loc) => or(
                path(loc, &["physicalLocation", "artifactLocation", "uri"])?,
                &dash,
            )
            .clone(),
        };
        let line = match loc {
            None => Value::from(0),
            Some(loc) => or(
                path(loc, &["physicalLocation", "region", "startLine"])?,
                &Value::from(0),
            )
            .clone(),
        };
        uris.insert(cl(Some(&uri)));
        let message = field(res, "message")?;
        let text = match message {
            Some(msg) => or(
                field(msg, "text")?,
                field(msg, "markdown")?.unwrap_or(&NULL),
            )
            .clone(),
            None => Value::Null,
        };
        rows.push(row(
            lvl,
            cl(Some(&uri)),
            as_number(&number_text(&line)),
            cl(field(res, "ruleId")?),
            cl(Some(&text)),
        ));
    }
    let files = u32::try_from(uris.len()).unwrap_or(u32::MAX);
    Ok(Stream {
        headline: format!(
            "sarif: {}, {}, {} in {}",
            counted(errors, "error"),
            counted(warnings, "warning"),
            counted(notes, "note"),
            counted(files, "file")
        ),
        counts: vec![
            ("errors".into(), f64::from(errors)),
            ("notes".into(), f64::from(notes)),
            ("warnings".into(), f64::from(warnings)),
        ],
        files: f64::from(files),
        rows,
    })
}
