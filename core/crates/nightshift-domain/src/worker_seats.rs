//! Who does an item's work: its `Builder`, `Review` and `Fallback` lines. A seat is a host with an
//! optional model and effort (`cursor model grok effort xhigh`); a review may be `none`; a
//! fallback is one or more seats joined by `;` or the word `then`.

/// One seat, as written after its line's colon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seat {
    None,
    Host {
        host: String,
        model: String,
        effort: String,
    },
}

/// Read a seat. `known` says whether a host is one this plugin knows, `name_ok` whether a model
/// or effort is a name a host accepts. An effort with no model is refused.
pub fn parse(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Option<Seat> {
    let spec = spec.trim();
    if spec.is_empty() || spec.contains(['\n', '\r']) {
        return None;
    }
    if spec == "none" {
        return Some(Seat::None);
    }
    let mut words = spec.split_whitespace();
    let host = words.next()?.to_owned();
    if !known(&host) {
        return None;
    }
    let (mut model, mut effort) = (String::new(), String::new());
    while let Some(word) = words.next() {
        let slot = match word {
            "model" => &mut model,
            "effort" => &mut effort,
            _ => return None,
        };
        let value = words.next().filter(|v| name_ok(v))?;
        value.clone_into(slot);
    }
    if !effort.is_empty() && model.is_empty() {
        return None;
    }
    Some(Seat::Host {
        host,
        model,
        effort,
    })
}

/// The seat as its line writes it.
#[must_use]
pub fn render(seat: &Seat) -> String {
    match seat {
        Seat::None => "none".to_owned(),
        Seat::Host {
            host,
            model,
            effort,
        } => {
            let mut line = host.clone();
            if !model.is_empty() {
                line.push_str(" model ");
                line.push_str(model);
            }
            if !effort.is_empty() {
                line.push_str(" effort ");
                line.push_str(effort);
            }
            line
        }
    }
}

/// A Builder's seat in its written form; `none` is not one.
pub fn canon_builder(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Option<String> {
    match parse(spec, known, name_ok)? {
        Seat::None => None,
        seat @ Seat::Host { .. } => Some(render(&seat)),
    }
}

/// A review seat in its written form, `none` included.
pub fn canon_review(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Option<String> {
    parse(spec, known, name_ok).map(|s| render(&s))
}

/// A fallback list in its written form: Builders' seats joined by `; `.
pub fn canon_fallback(
    spec: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let spec = spec.replace(" then ", ";");
    let seats = spec
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| canon_builder(p, known, name_ok))
        .collect::<Option<Vec<String>>>()?;
    (!seats.is_empty()).then(|| seats.join("; "))
}

/// The word an earlier plan's line gives an item's Builder.
pub const EARLIER_BUILDER: &str = "Worker";

/// Which of an item's lines a seat line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Builder,
    Review,
    Fallback,
}

impl Role {
    const ALL: [Self; 3] = [Self::Builder, Self::Review, Self::Fallback];

    fn label(self) -> &'static str {
        match self {
            Self::Builder => "Builder",
            Self::Review => "Review",
            Self::Fallback => "Fallback",
        }
    }

    /// The word the `agents` report names the line by.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Builder => "builder",
            Self::Review => "review",
            Self::Fallback => "fallback",
        }
    }

    /// The line as an item carries it.
    #[must_use]
    pub fn line(self, spec: &str) -> String {
        format!("  - {}: {spec}", self.label())
    }

    /// The role and the spec of an item line, when it is a seat line. A plan written earlier names
    /// its Builder in a `Worker:` line.
    fn of(line: &str) -> Option<(Self, &str)> {
        let rest = line.trim_start().strip_prefix("- ")?;
        let (label, spec) = rest.split_once(':')?;
        let role = Self::ALL
            .into_iter()
            .find(|r| r.label() == label || (*r == Self::Builder && label == EARLIER_BUILDER))?;
        Some((role, spec.trim_start()))
    }
}

fn is_box(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() >= 5
        && line.starts_with("- [")
        && matches!(b[3], b' ' | b'x' | b'X' | b'-')
        && b[4] == b']'
}

/// The item's box line and the last line under it: the lines up to the next box, heading or
/// unindented line.
#[must_use]
pub fn span(lines: &[&str], id: &str) -> Option<(usize, usize)> {
    let text = |i: usize| lines[i].strip_suffix('\r').unwrap_or(lines[i]);
    let start = (0..lines.len()).find(|&i| is_box(text(i)) && crate::plan::carries(text(i), id))?;
    let end = (start + 1..lines.len())
        .find(|&i| {
            let t = text(i);
            is_box(t)
                || t.starts_with("## ")
                || (!t.is_empty() && !t.starts_with(char::is_whitespace))
        })
        .map_or(lines.len() - 1, |i| i - 1);
    Some((start, end))
}

/// The item's seat lines, each role's spec, empty when it has none; `None` when no item carries
/// `id`.
#[must_use]
pub fn read(text: &str, id: &str) -> Option<[String; 3]> {
    let lines: Vec<&str> = text.lines().collect();
    let (start, end) = span(&lines, id)?;
    let mut specs: [String; 3] = Default::default();
    for line in &lines[start + 1..=end] {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some((role, spec)) = Role::of(line) {
            spec.clone_into(&mut specs[role as usize]);
        }
    }
    Some(specs)
}

/// The report of an item's seat lines.
#[must_use]
pub fn report(specs: &[String; 3]) -> String {
    let mut out = String::new();
    for r in Role::ALL {
        out.push_str(r.word());
        out.push(' ');
        out.push_str(&specs[r as usize]);
        out.push('\n');
    }
    out
}

/// The list with the item's seat lines set: for each role in `set`, its line replaced by the
/// given one, added under the box when the item had none, or removed for `None`. `None` when no
/// item carries `id`.
#[must_use]
pub fn rewrite(text: &str, id: &str, set: &[(Role, Option<String>)]) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let bare: Vec<&str> = lines.iter().map(|l| l.trim_end_matches('\n')).collect();
    let (start, end) = span(&bare, id)?;
    let has = |role: Role| {
        bare[start + 1..=end]
            .iter()
            .any(|l| Role::of(l.strip_suffix('\r').unwrap_or(l)).is_some_and(|(r, _)| r == role))
    };
    let mut out = String::new();
    for (i, raw) in lines.iter().enumerate() {
        if i == start {
            push_line(&mut out, raw);
            for role in Role::ALL.into_iter().filter(|role| !has(*role)) {
                if let Some(Some(line)) = wanted(set, role) {
                    out.push_str(line);
                    out.push('\n');
                }
            }
            continue;
        }
        let t = bare[i].strip_suffix('\r').unwrap_or(bare[i]);
        let next = (i > start && i <= end)
            .then(|| Role::of(t))
            .flatten()
            .and_then(|(role, _)| wanted(set, role));
        match next {
            Some(Some(line)) => {
                out.push_str(line);
                out.push('\n');
            }
            Some(None) => {}
            None => push_line(&mut out, raw),
        }
    }
    Some(out)
}

/// The line `set` gives `role`: `Some(None)` to remove it, `None` when `set` leaves it alone.
fn wanted(set: &[(Role, Option<String>)], role: Role) -> Option<&Option<String>> {
    set.iter().find(|(r, _)| *r == role).map(|(_, l)| l)
}

/// Writes `raw`, ending it with a line feed when it has none.
fn push_line(out: &mut String, raw: &str) {
    out.push_str(raw);
    if !raw.ends_with('\n') {
        out.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(h: &str) -> bool {
        matches!(h, "claude" | "codex" | "cursor")
    }

    fn name_ok(n: &str) -> bool {
        !n.is_empty()
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }

    #[test]
    fn seats_read_and_write_as_the_items_carry_them() {
        assert_eq!(
            canon_builder("  cursor model grok effort xhigh ", &known, &name_ok).as_deref(),
            Some("cursor model grok effort xhigh")
        );
        assert_eq!(canon_builder("none", &known, &name_ok), None);
        assert_eq!(
            canon_review("none", &known, &name_ok).as_deref(),
            Some("none")
        );
        assert_eq!(
            canon_builder("claude effort high", &known, &name_ok),
            None,
            "an effort needs a model"
        );
        assert_eq!(canon_builder("vim", &known, &name_ok), None);
        assert_eq!(
            canon_fallback("cursor model a then claude; ; codex", &known, &name_ok).as_deref(),
            Some("cursor model a; claude; codex")
        );
        assert_eq!(canon_fallback(" ; ", &known, &name_ok), None);
    }

    #[test]
    fn an_items_lines_are_replaced_added_and_removed_in_place() {
        let list = "## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Worker: claude\n  - Done when: x\n- [ ] **2. Two.** <!-- id: bb22 -->\n";
        let next = rewrite(
            list,
            "aa11",
            &[
                (Role::Builder, None),
                (Role::Review, Some(Role::Review.line("none"))),
            ],
        )
        .expect("the item is found");
        assert_eq!(next, "## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Review: none\n  - Done when: x\n- [ ] **2. Two.** <!-- id: bb22 -->\n");
        assert_eq!(
            report(&read(&next, "aa11").expect("found")),
            "builder \nreview none\nfallback \n"
        );
        assert!(rewrite(list, "zz99", &[]).is_none());
    }
}
