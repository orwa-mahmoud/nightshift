//! npm audit's JSON report: each vulnerable package as a row.

use super::{cl, counted, field, number_text, or, row, Stream, Value, JSON};

pub(super) fn audit(doc: &Value) -> Result<Stream, String> {
    let Value::Object(report) = doc else {
        return Err("the report is not via JSON object".to_owned());
    };
    if report.contains_key("advisories") && !report.contains_key("auditReportVersion") {
        return Err("the report predates npm audit version 7".to_owned());
    }
    let vulns = match report.get("vulnerabilities") {
        Some(Value::Object(vuln)) if report.contains_key("auditReportVersion") => vuln,
        _ => return Err("the report has no npm audit vulnerabilities object".to_owned()),
    };
    let mut names: Vec<&String> = vulns.keys().collect();
    names.sort();
    let info = Value::String("info".into());
    let sev = |vuln: &Value| -> Result<&'static str, String> {
        Ok(match or(field(vuln, "severity")?, &info).as_str() {
            Some("critical") => "critical",
            Some("high") => "high",
            Some("moderate") => "moderate",
            Some("low") => "low",
            _ => "info",
        })
    };
    let mut tally = [0u32; 5];
    let mut rows = Vec::new();
    for name in &names {
        let vuln = &vulns[*name];
        let severity = sev(vuln)?;
        let slot = ["critical", "high", "moderate", "low", "info"]
            .iter()
            .position(|known| *known == severity)
            .unwrap_or(4);
        tally[slot] += 1;
        let empty = Value::Array(Vec::new());
        let title = match or(field(vuln, "via")?, &empty) {
            Value::Array(via) if via.is_empty() => "-".to_owned(),
            Value::Array(via) => match &via[0] {
                obj @ Value::Object(_) => {
                    cl(Some(or(field(obj, "title")?, &Value::String("-".into()))))
                }
                other => cl(Some(&Value::String(number_text(other)))),
            },
            Value::String(severity) if severity.is_empty() => "-".to_owned(),
            Value::Object(obj) if obj.is_empty() => "-".to_owned(),
            Value::Number(zero) if zero.as_f64() == Some(0.0) => "-".to_owned(),
            _ => return Err(JSON.to_owned()),
        };
        let fix = match or(field(vuln, "fixAvailable")?, &Value::Bool(false)) {
            Value::Bool(false) => "none",
            _ => "available",
        };
        let dash = Value::String("-".into());
        rows.push(row(
            severity,
            cl(Some(&Value::String((*name).clone()))),
            0.0,
            cl(Some(or(field(vuln, "range")?, &dash))),
            format!("{title}; fix: {fix}"),
        ));
    }
    let [critical, high, moderate, low, slot] = tally;
    let total = u32::try_from(names.len()).unwrap_or(u32::MAX);
    Ok(Stream {
        headline: format!(
            "npm-audit: {}: {critical} critical, {high} high, {moderate} moderate, {low} low, {slot} info",
            counted(total, "vulnerable package")
        ),
        counts: vec![
            ("critical".into(), f64::from(critical)),
            ("high".into(), f64::from(high)),
            ("info".into(), f64::from(slot)),
            ("low".into(), f64::from(low)),
            ("moderate".into(), f64::from(moderate)),
            ("total".into(), f64::from(total)),
        ],
        files: f64::from(total),
        rows,
    })
}
