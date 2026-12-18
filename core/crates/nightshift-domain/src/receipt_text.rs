//! Edits the runtime makes to a receipt's text: a generated block, links that follow a rename,
//! and the label the receipt belongs to.

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split_terminator('\n')
}

fn bare(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

fn joined<'a>(out: impl IntoIterator<Item = &'a str>) -> String {
    out.into_iter()
        .fold(String::new(), |text, line| text + line + "\n")
}

/// The text with the block `name` set to `body`: replaced where it stands, or added at the end,
/// after one blank line, the first time.
#[must_use]
pub fn write_block(text: &str, name: &str, body: &str) -> String {
    let first = format!("<!-- nightshift:{name} -->");
    let last = format!("<!-- /nightshift:{name} -->");
    let present = lines(text).any(|line| line == first);
    let block: Vec<&str> = std::iter::once(first.as_str())
        .chain(lines(body))
        .chain(std::iter::once(last.as_str()))
        .collect();
    let (mut out, mut kept): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    let (mut done, mut skip) = (false, false);
    for line in lines(text) {
        if bare(line) == first {
            if !done {
                out.extend(&block);
            }
            done = true;
            skip = true;
        } else if skip && bare(line) == last {
            skip = false;
        } else if skip {
        } else if present {
            out.push(line);
        } else {
            kept.push(line);
        }
    }
    if present {
        return joined(out);
    }
    while kept
        .last()
        .is_some_and(|l| bare(l).chars().all(char::is_whitespace))
    {
        kept.pop();
    }
    let had = !kept.is_empty();
    out.extend(kept);
    if had {
        out.push("");
    }
    out.extend(&block);
    joined(out)
}

/// Every literal `old` replaced with `new`, line by line.
#[must_use]
pub fn replace_links(text: &str, old: &str, new: &str) -> String {
    lines(text).fold(String::new(), |out, line| {
        out + &line.replace(old, new) + "\n"
    })
}

/// The label a receipt last recorded with `<!-- item: … -->`, when it recorded one.
#[must_use]
pub fn tracked_label(text: &str) -> Option<&str> {
    lines(text)
        .filter_map(|line| {
            let rest = line.strip_prefix("<!-- item: ")?;
            let trimmed = rest.trim_end_matches([' ', '\t', '\r', '\u{b}', '\u{c}']);
            trimmed.strip_suffix(" -->")
        })
        .last()
}

/// The receipt once its item is called `now`: the heading follows when it was the old label, a
/// line under it names the old label and the day, and the item note takes the new label. With no
/// earlier note, one is added at the end.
#[must_use]
pub fn track_label(text: &str, now: &str, day: &str) -> Option<String> {
    let was = tracked_label(text).map(str::to_owned);
    if was.as_deref() == Some(now) {
        return None;
    }
    let Some(was) = was else {
        return Some(format!("{text}\n<!-- item: {now} -->\n"));
    };
    let mut out = String::new();
    let mut headed = false;
    for line in lines(text) {
        let plain = bare(line);
        if !headed && plain.starts_with("# ") {
            headed = true;
            push_renamed_heading(&mut out, line, &was, now, day);
        } else if tracked_label(plain).is_some() {
            for part in ["<!-- item: ", now, " -->\n"] {
                out.push_str(part);
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    Some(out)
}

/// The heading `line`, renamed to `now` when it named `was`, and the line under it that names
/// the old label and the day.
fn push_renamed_heading(out: &mut String, line: &str, was: &str, now: &str, day: &str) {
    let heading = if bare(line) == format!("# {was}") {
        format!("# {now}")
    } else {
        line.to_owned()
    };
    for part in [
        heading.as_str(),
        "\n\nRenamed from ",
        was,
        " on ",
        day,
        ".\n",
    ] {
        out.push_str(part);
    }
}
