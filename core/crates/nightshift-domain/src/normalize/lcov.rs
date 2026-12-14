//! An lcov tracefile: each file's lines, functions and branches as rows.

use super::coverage::{band, percent};
use super::{awk_number, nt, plural, row, Row, Stream};

pub(super) fn lcov(text: &str) -> Result<Stream, String> {
    let (mut sf, mut lf, mut lh, mut have) = (String::new(), 0.0, 0.0, false);
    let (mut files, mut tlf, mut tlh) = (0u32, 0.0, 0.0);
    let mut rows = Vec::new();
    let mut record = |sf: &str, lf: f64, lh: f64, rows: &mut Vec<Row>| {
        files += 1;
        tlf += lf;
        tlh += lh;
        rows.push(row(
            band(lh, lf),
            nt(sf),
            0.0,
            "lines".to_owned(),
            format!(
                "{}/{} lines covered ({})",
                lh.trunc(),
                lf.trunc(),
                percent(lh, lf)
            ),
        ));
    };
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.chars().all(|c| c == ' ' || c == '\t') {
            continue;
        }
        if let Some(v) = line.strip_prefix("SF:") {
            v.clone_into(&mut sf);
            (lf, lh, have) = (0.0, 0.0, true);
        } else if let Some(v) = line.strip_prefix("LF:") {
            lf = awk_number(v);
        } else if let Some(v) = line.strip_prefix("LH:") {
            lh = awk_number(v);
        } else if line == "end_of_record" && have {
            record(&sf, lf, lh, &mut rows);
            have = false;
        }
    }
    if have {
        record(&sf, lf, lh, &mut rows);
    }
    if files == 0 {
        return Err("the input holds no lcov SF records".to_owned());
    }
    Ok(Stream {
        headline: format!(
            "lcov: {} lines covered, {}/{} in {}",
            percent(tlh, tlf),
            tlh.trunc(),
            tlf.trunc(),
            plural(files, "file")
        ),
        counts: vec![("linesCovered".into(), tlh), ("linesTotal".into(), tlf)],
        files: f64::from(files),
        rows,
    })
}
