//! The picture itself: each database's tables as boxes, the lines between them, and what the marks
//! mean.

use std::fmt::Write as _;

use super::layout::{self, height, Branch, Layout, Look, Net, BOX, HEAD, ROW};
use super::{Column, Database, Table};
use crate::words::signed;
use crate::xml_text::escape;

const EDGE: i64 = 20;
/// The room between two databases, around each one's tables, and for its name.
const BETWEEN: i64 = 24;
const INSET: i64 = 18;
const NAME: i64 = 30;
/// The width databases stand side by side in before the next starts a line of its own.
const WIDE: i64 = 1280;
const LEGEND: i64 = 34;
const TURN: i64 = 7;
/// Where a row's words start: after the mark of what kind of key it is.
const WORDS: i64 = 44;

const NEW: &str = "#1a7f37";
const REMOVED: &str = "#cf222e";
const CHANGED: &str = "#9a6700";
const QUIET: &str = "#8c959f";
const DASHED: &str = " stroke-dasharray=\"6 4\"";
/// The text attribute that strikes a removed name through.
const STRIKE: &str = " text-decoration=\"line-through\"";

const STYLE: &str = "<style>.h{font:600 13px system-ui,-apple-system,'Segoe UI',sans-serif;fill:#1f2328}.c{font:12px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;fill:#1f2328}.t{font:11px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;fill:#57606a}.d{font:600 14px system-ui,-apple-system,'Segoe UI',sans-serif;fill:#57606a}.k{font:700 9px system-ui,-apple-system,'Segoe UI',sans-serif}.l{font:12px system-ui,-apple-system,'Segoe UI',sans-serif;fill:#57606a}</style>\n";

fn cut(s: &str, n: i64) -> String {
    let keep = usize::try_from(n).unwrap_or(0);
    if s.chars().count() <= keep {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(keep.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// How many characters fit at the right of a row whose name takes `n`.
fn room(n: i64) -> i64 {
    ((BOX - WORDS - 22) * 10 - 72 * n) / 66
}

/// What kind of key a column is: its mark, the mark's colour, and what the mark means.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Primary,
    Foreign,
    Unique,
}

impl Key {
    const ALL: [Self; 3] = [Self::Primary, Self::Foreign, Self::Unique];

    fn of(c: &Column) -> Option<Self> {
        let detail = c.detail.to_lowercase();
        if detail.contains("primary key") {
            Some(Self::Primary)
        } else if c.refers.is_some() {
            Some(Self::Foreign)
        } else {
            detail.contains("unique").then_some(Self::Unique)
        }
    }

    fn mark(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Primary => ("PK", "#8a5a00", "#fff1c9"),
            Self::Foreign => ("FK", "#0a58ca", "#dfebff"),
            Self::Unique => ("UQ", "#6639ba", "#efe5ff"),
        }
    }

    fn means(self) -> &'static str {
        match self {
            Self::Primary => "primary key",
            Self::Foreign => "points to another table",
            Self::Unique => "unique",
        }
    }

    fn draw(self, out: &mut String, x: i64, middle: i64) {
        let (mark, ink, fill) = self.mark();
        put!(
            out,
            "<rect x=\"{x}\" y=\"{}\" width=\"24\" height=\"14\" rx=\"4\" fill=\"{fill}\"/><text x=\"{}\" y=\"{}\" class=\"k\" fill=\"{ink}\" text-anchor=\"middle\">{mark}</text>\n",
            middle - 7,
            x + 12,
            middle + 3
        );
    }
}

struct Style {
    border: &'static str,
    fill: &'static str,
    dash: &'static str,
    mark: &'static str,
}

fn style(state: &str) -> Style {
    let (border, fill, dash, mark) = match state {
        "new" => (NEW, "#e6f4ea", "", "＋ "),
        "removed" => (REMOVED, "#fde8e8", DASHED, "－ "),
        "changed" => (CHANGED, "#fff8e1", "", "～ "),
        _ => (QUIET, "#f6f8fa", DASHED, ""),
    };
    Style {
        border,
        fill,
        dash,
        mark,
    }
}

/// A column row's background, left and right text, and strike-through.
fn cells(table_state: &str, c: &Column) -> (&'static str, String, String, &'static str) {
    if table_state == "changed" || table_state == "context" {
        return changed_cells(c);
    }
    let strike = if table_state == "removed" { STRIKE } else { "" };
    ("", c.name.clone(), c.kind.clone(), strike)
}

/// A column row of a changed table, marked by how the column changed.
fn changed_cells(c: &Column) -> (&'static str, String, String, &'static str) {
    let detail_or_kind = || {
        if c.detail.is_empty() {
            c.kind.clone()
        } else {
            c.detail.clone()
        }
    };
    match c.state.as_str() {
        "added" => {
            let right = if c.detail.is_empty() || c.kind.is_empty() {
                detail_or_kind()
            } else {
                format!("{} · {}", c.kind, c.detail)
            };
            ("#dafbe1", format!("＋ {}", c.name), right, "")
        }
        "removed" => (
            "#ffebe9",
            format!("－ {}", c.name),
            detail_or_kind(),
            STRIKE,
        ),
        "changed" => ("#fff8c5", format!("～ {}", c.name), detail_or_kind(), ""),
        _ => ("", c.name.clone(), c.kind.clone(), ""),
    }
}

fn row(out: &mut String, table_state: &str, c: &Column, x: i64, y: i64) {
    let (bg, left, right, strike) = cells(table_state, c);
    if !bg.is_empty() {
        put!(
            out,
            "<rect x=\"{}\" y=\"{y}\" width=\"{}\" height=\"{ROW}\" fill=\"{bg}\"/>\n",
            x + 1,
            BOX - 2
        );
    }
    if let Some(key) = Key::of(c) {
        key.draw(out, x + 10, y + ROW / 2);
    }
    let left = cut(&left, 26);
    put!(
        out,
        "<text x=\"{}\" y=\"{}\" class=\"c\"{strike}>{}</text>\n",
        x + WORDS,
        y + 15,
        escape(&left)
    );
    put!(
        out,
        "<text x=\"{}\" y=\"{}\" class=\"t\" text-anchor=\"end\">{}</text>\n",
        x + BOX - 10,
        y + 15,
        escape(&cut(&right, room(signed(left.chars().count()))))
    );
}

fn table(out: &mut String, t: &Table, x: i64, y: i64) {
    let st = style(&t.state);
    let h = height(t);
    put!(
        out,
        "<rect x=\"{x}\" y=\"{y}\" width=\"{BOX}\" height=\"{h}\" rx=\"8\" fill=\"#ffffff\"/>\n"
    );
    put!(
        out,
        "<path d=\"M{x} {} a8 8 0 0 1 8 -8 h{} a8 8 0 0 1 8 8 v{} h-{BOX} z\" fill=\"{}\"/>\n",
        y + 8,
        BOX - 16,
        HEAD - 8,
        st.fill
    );
    let strike = if t.state == "removed" { STRIKE } else { "" };
    let note = if t.note.is_empty() {
        String::new()
    } else {
        format!("  · {}", t.note)
    };
    put!(
        out,
        "<text x=\"{}\" y=\"{}\" class=\"h\"{strike}>{}</text>\n",
        x + 12,
        y + 21,
        escape(&cut(&format!("{}{}{note}", st.mark, t.name), 44))
    );
    let mut ry = y + HEAD;
    for i in t.drawn() {
        row(out, &t.state, &t.columns[i], x, ry);
        ry += ROW;
    }
    if t.state == "context" {
        put!(
            out,
            "<text x=\"{}\" y=\"{}\" class=\"t\">… unchanged columns</text>\n",
            x + WORDS,
            ry + 15
        );
    }
    put!(
        out,
        "<path d=\"M{x} {} h{BOX}\" stroke=\"{}\"/>\n",
        y + HEAD,
        st.border
    );
    put!(out, "<rect x=\"{x}\" y=\"{y}\" width=\"{BOX}\" height=\"{h}\" rx=\"8\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\"{}/>\n", st.border, st.dash);
}

/// A line through `points`, its corners rounded.
fn line(points: &Branch) -> String {
    let mut d = String::new();
    put!(d, "M{} {}", points[0].0, points[0].1);
    for w in points.windows(3) {
        let [(ax, ay), (bx, by), (cx, cy)] = [w[0], w[1], w[2]];
        let r = TURN
            .min((bx - ax).abs().max((by - ay).abs()) / 2)
            .min((cx - bx).abs().max((cy - by).abs()) / 2);
        put!(
            d,
            " L{} {} Q{bx} {by} {} {}",
            bx - r * (bx - ax).signum(),
            by - r * (by - ay).signum(),
            bx + r * (cx - bx).signum(),
            by + r * (cy - by).signum()
        );
    }
    if let Some((x, y)) = points.last() {
        put!(d, " L{x} {y}");
    }
    d
}

/// The end of a line at a box's edge, `side` 1 on the box's right and -1 on its left: three toes
/// where many rows can stand, one bar where one does, an arrow at a renamed table's new name.
fn end(many: bool, look: Look, side: i64, (x, y): (i64, i64)) -> String {
    match (look, many) {
        (Look::Renamed, false) => String::new(),
        (Look::Renamed, true) => format!("M{x} {y} l{} -4 M{x} {y} l{0} 4", side * 7),
        (_, true) => {
            let toe = x + side * 10;
            format!("M{toe} {y} L{x} {} M{toe} {y} L{x} {}", y - 6, y + 6)
        }
        (_, false) => format!("M{} {} v12", x + side * 6, y - 6),
    }
}

fn net(out: &mut String, db: &Database, l: &Layout, n: &Net) {
    let (colour, dash) = match n.look {
        Look::New => (NEW, ""),
        Look::Removed => (REMOVED, DASHED),
        Look::Kept => (QUIET, ""),
        Look::Renamed => (CHANGED, DASHED),
    };
    let (mut lines, mut ends) = (String::new(), String::new());
    for to in &n.to {
        let points = l.branch(db, n, *to);
        lines.push_str(&line(&points));
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            if ends.is_empty() {
                ends.push_str(&end(n.turned, n.look, 1, *first));
            }
            ends.push_str(&end(!n.turned, n.look, -1, *last));
        }
    }
    put!(
        out,
        "<path d=\"{lines}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"1.5\"{dash}/>\n"
    );
    put!(
        out,
        "<path d=\"{ends}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"1.5\"/>\n"
    );
}

/// What the marks that appear mean, and how wide that line is.
fn legend(dbs: &[&Database], y: i64) -> (String, i64) {
    let tables = || dbs.iter().flat_map(|db| &db.tables).filter(|t| t.shown());
    let columns = || tables().flat_map(|t| t.drawn().map(move |i| &t.columns[i]));
    let (mut out, mut x) = (String::new(), EDGE);
    let say = |out: &mut String, x: &mut i64, words: &str| {
        put!(
            out,
            "<text x=\"{x}\" y=\"{}\" class=\"l\">{words}</text>\n",
            y + 4
        );
        *x += signed(words.chars().count()) * 7 + 22;
    };
    for (state, column, colour, word) in [
        ("new", "added", NEW, "＋ added"),
        ("removed", "removed", REMOVED, "－ removed"),
        ("changed", "changed", CHANGED, "～ changed"),
    ] {
        if tables().any(|t| t.state == state) || columns().any(|c| c.state == column) {
            put!(out, "<rect x=\"{x}\" y=\"{}\" width=\"10\" height=\"10\" rx=\"3\" fill=\"{colour}\"/>\n", y - 5);
            x += 16;
            say(&mut out, &mut x, word);
        }
    }
    for key in Key::ALL {
        if columns().any(|c| Key::of(c) == Some(key)) {
            key.draw(&mut out, x, y);
            x += 30;
            say(&mut out, &mut x, key.means());
        }
    }
    (out, x)
}

/// One database at its place: its links first, so that its tables stand over them.
fn database(body: &mut String, db: &Database, l: &Layout, (x, y): (i64, i64)) {
    put!(body, "<g transform=\"translate({x} {y})\">\n");
    for n in &l.nets {
        net(body, db, l, n);
    }
    for (t, at) in db.tables.iter().zip(&l.at) {
        if let Some((tx, ty)) = at {
            table(body, t, *tx, *ty);
        }
    }
    body.push_str("</g>\n");
}

/// The picture of `dbs`, or none when no table is left to draw.
pub(super) fn picture(dbs: &[Database]) -> Option<String> {
    let dbs: Vec<&Database> = dbs
        .iter()
        .filter(|db| db.tables.iter().any(Table::shown))
        .collect();
    if dbs.is_empty() {
        return None;
    }
    let laid: Vec<Layout> = dbs.iter().map(|db| layout::lay_out(db)).collect();
    // One database stands on the page itself; several each stand on a sheet that names it.
    let many = dbs.len() > 1;
    let (inset, name) = if many { (INSET, NAME) } else { (0, 0) };
    let wide = laid
        .iter()
        .map(|l| l.width + 2 * inset)
        .fold(WIDE, i64::max);
    let (mut x, mut y, mut deep, mut width) = (EDGE, EDGE, 0, 0);
    let mut body = String::new();
    for (db, l) in dbs.iter().zip(&laid) {
        let (w, h) = (l.width + 2 * inset, l.height + 2 * inset + name);
        if x > EDGE && x + w > EDGE + wide {
            (x, y, deep) = (EDGE, y + deep + BETWEEN, 0);
        }
        if many {
            put!(body, "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"14\" fill=\"#f3f5f9\"/>\n");
            put!(
                body,
                "<text x=\"{}\" y=\"{}\" class=\"d\">{}</text>\n",
                x + inset,
                y + 27,
                escape(&db.name)
            );
        }
        database(&mut body, db, l, (x + inset, y + inset + name));
        x += w + BETWEEN;
        width = width.max(x - BETWEEN);
        deep = deep.max(h);
    }
    let (marks, needs) = legend(&dbs, y + deep + LEGEND);
    let (width, height) = (width.max(needs) + EDGE, y + deep + LEGEND + EDGE);
    let mut out = String::new();
    put!(out, "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" role=\"img\" aria-label=\"Database changes\">\n");
    out.push_str(STYLE);
    put!(
        out,
        "<rect width=\"{width}\" height=\"{height}\" fill=\"#ffffff\"/>\n"
    );
    out.push_str(&body);
    out.push_str(&marks);
    out.push_str("</svg>\n");
    Some(out)
}
