//! The database diagram, drawn from the facts each item that changes a database writes in its
//! receipt's folder (`database.md`): one Markdown table of Database, Table, Change, Column, Type,
//! Detail and References. Per item it shows that item's change; for the shift it shows the net
//! change across every item and names the item behind each mark. The model writes the facts;
//! Nightshift draws.

use std::fmt::Write as _;

const BOX: i64 = 320;
const HEAD: i64 = 30;
const ROW: i64 = 22;
const GAPX: i64 = 400;
const GAPY: i64 = 20;
const EDGE: i64 = 20;
const DBHEAD: i64 = 28;

/// One fact row: the item, then database, table, change, column, type, detail, references.
pub type Fact = [String; 8];

/// The fact rows of one item's `database.md`.
#[must_use]
pub fn rows(item: &str, text: &str) -> Vec<Fact> {
    let mut out = Vec::new();
    for raw in text.split_terminator('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let trimmed = line.trim_start_matches([' ', '\t']);
        let Some(inner) = trimmed.strip_prefix('|') else {
            continue;
        };
        let inner = inner.trim_end_matches([' ', '\t']);
        let inner = inner.strip_suffix('|').unwrap_or(inner);
        let cells: Vec<&str> = inner.split('|').collect();
        let c: Vec<String> = (0..7)
            .map(|i| {
                cells.get(i).map_or(String::new(), |v| {
                    v.trim_matches([' ', '\t']).replace('\t', " ")
                })
            })
            .collect();
        if c[0].to_lowercase() == "database" && c[1].to_lowercase() == "table" {
            continue;
        }
        let sep = c[0].strip_prefix(':').unwrap_or(&c[0]);
        let sep = sep.strip_suffix(':').unwrap_or(sep);
        if !sep.is_empty() && sep.bytes().all(|b| b == b'-') {
            continue;
        }
        if c[1].is_empty() {
            continue;
        }
        out.push([
            item.to_owned(),
            c[0].clone(),
            c[1].clone(),
            c[2].clone(),
            c[3].clone(),
            c[4].clone(),
            c[5].clone(),
            c[6].clone(),
        ]);
    }
    out
}

#[derive(Default, Clone)]
struct Column {
    name: String,
    state: String,
    kind: String,
    detail: String,
    refers: Option<String>,
    y: Option<i64>,
}

#[derive(Default, Clone)]
struct Table {
    name: String,
    state: String,
    note: String,
    renamed: Option<usize>,
    columns: Vec<Column>,
    level: i64,
    at: Option<(i64, i64)>,
}

impl Table {
    fn shown(&self) -> bool {
        !self.state.is_empty() && self.state != "gone"
    }

    fn rows(&self) -> i64 {
        let n = self.columns.iter().filter(|c| c.state != "gone").count();
        i64::try_from(n).unwrap_or(0) + i64::from(self.state == "context")
    }

    fn column(&mut self, name: &str) -> usize {
        if let Some(i) = self.columns.iter().position(|c| c.name == name) {
            return i;
        }
        self.columns.push(Column {
            name: name.to_owned(),
            ..Column::default()
        });
        self.columns.len() - 1
    }
}

struct Database {
    name: String,
    tables: Vec<Table>,
}

struct Model {
    dbs: Vec<Database>,
    net: bool,
}

fn lowerword(s: &str) -> String {
    s.to_lowercase().trim_start_matches([' ', '\t']).to_owned()
}

fn renamed_from(change: &str) -> String {
    let s = change.trim_start_matches([' ', '\t']);
    let s = s
        .strip_prefix("Renamed from")
        .or_else(|| s.strip_prefix("renamed from"))
        .unwrap_or(s);
    s.trim_start_matches([' ', '\t']).to_owned()
}

impl Model {
    fn table(&mut self, db: &str, t: &str) -> (usize, usize) {
        let d = self
            .dbs
            .iter()
            .position(|x| x.name == db)
            .unwrap_or_else(|| {
                self.dbs.push(Database {
                    name: db.to_owned(),
                    tables: Vec::new(),
                });
                self.dbs.len() - 1
            });
        let tables = &mut self.dbs[d].tables;
        let i = tables.iter().position(|x| x.name == t).unwrap_or_else(|| {
            tables.push(Table {
                name: t.to_owned(),
                ..Table::default()
            });
            tables.len() - 1
        });
        (d, i)
    }

    fn note(&self, d: &str, item: &str) -> String {
        match (self.net && !item.is_empty(), d.is_empty()) {
            (false, _) => d.to_owned(),
            (true, true) => format!("item {item}"),
            (true, false) => format!("{d} · item {item}"),
        }
    }

    fn table_row(&mut self, db: &str, t: &str, change: &str) {
        let (d, k) = self.table(db, t);
        let w = lowerword(change);
        if w.starts_with("renamed from ") {
            let old = renamed_from(change);
            let (_, ok) = self.table(db, &old);
            let tables = &mut self.dbs[d].tables;
            let old_state = if tables[ok].state == "new" {
                "gone"
            } else {
                "removed"
            };
            old_state.clone_into(&mut tables[ok].state);
            "new".clone_into(&mut tables[k].state);
            tables[k].note = format!("renamed from {old}");
            tables[k].renamed = Some(ok);
            return;
        }
        let table = &mut self.dbs[d].tables[k];
        match w.as_str() {
            "new" => "new".clone_into(&mut table.state),
            "removed" => {
                let next = if table.state == "new" {
                    "gone"
                } else {
                    "removed"
                };
                next.clone_into(&mut table.state);
            }
            "changed" if table.state != "new" => "changed".clone_into(&mut table.state),
            "changed" => {}
            _ if table.state.is_empty() => "context".clone_into(&mut table.state),
            _ => {}
        }
    }

    fn column_row(&mut self, db: &str, name: &str, fact: &Fact) {
        let (column, change, kind, detail, refers, item) =
            (&fact[4], &fact[3], &fact[5], &fact[6], &fact[7], &fact[0]);
        let (di, ti) = self.table(db, name);
        let w = lowerword(change);
        let rename = w.starts_with("renamed from ").then(|| {
            let from = renamed_from(change);
            Rename {
                old_note: self.note("", item),
                added_note: self.note(&format!("was {from}"), item),
                from,
            }
        });
        let detail_note = self.note(detail, item);
        let table = &mut self.dbs[di].tables[ti];
        table.touch(&w);
        if let Some(rename) = rename {
            table.rename(column, kind, refers, rename);
            return;
        }
        let table_new = table.state == "new";
        let ck = table.column(column);
        let c = &mut table.columns[ck];
        if !kind.is_empty() {
            kind.clone_into(&mut c.kind);
        }
        if !refers.is_empty() {
            c.refers = Some(refers.clone());
        }
        c.change(&w, table_new, detail, detail_note);
    }
}

/// A column renamed: the name it had, and the notes for the old and the new column.
struct Rename {
    from: String,
    old_note: String,
    added_note: String,
}

impl Table {
    /// The table's state once a column change `w` is read: a table seen only through kept
    /// columns is context, any other change makes it changed.
    fn touch(&mut self, w: &str) {
        let changes = !w.is_empty() && w != "kept";
        if self.state.is_empty() || self.state == "gone" {
            let next = if changes { "changed" } else { "context" };
            next.clone_into(&mut self.state);
        }
        if self.state == "context" && changes {
            "changed".clone_into(&mut self.state);
        }
    }

    /// The old column removed, or gone when it was only just added, and `column` added in its
    /// place.
    fn rename(&mut self, column: &str, kind: &str, refers: &str, r: Rename) {
        let ock = self.column(&r.from);
        if self.columns[ock].state == "added" || self.state == "new" {
            "gone".clone_into(&mut self.columns[ock].state);
        } else {
            "removed".clone_into(&mut self.columns[ock].state);
            self.columns[ock].detail = r.old_note;
        }
        let ck = self.column(column);
        let c = &mut self.columns[ck];
        "added".clone_into(&mut c.state);
        kind.clone_into(&mut c.kind);
        c.detail = r.added_note;
        if !refers.is_empty() {
            c.refers = Some(refers.to_owned());
        }
    }
}

impl Column {
    /// The column's state once change `w` is read; a removal of a column the shift added, or in
    /// a new table, leaves nothing to draw.
    fn change(&mut self, w: &str, table_new: bool, detail: &str, detail_note: String) {
        match w {
            "added" => {
                "added".clone_into(&mut self.state);
                self.detail = detail_note;
            }
            "removed" if self.state == "added" || table_new => "gone".clone_into(&mut self.state),
            "removed" => {
                "removed".clone_into(&mut self.state);
                self.detail = detail_note;
            }
            "changed" => {
                if self.state != "added" {
                    "changed".clone_into(&mut self.state);
                }
                self.detail = detail_note;
            }
            _ if self.state.is_empty() => {
                "kept".clone_into(&mut self.state);
                if !detail.is_empty() {
                    detail.clone_into(&mut self.detail);
                }
            }
            _ => {}
        }
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn chars(s: &str) -> i64 {
    i64::try_from(s.chars().count()).unwrap_or(i64::MAX)
}

fn cut(s: &str, n: i64) -> String {
    if chars(s) <= n {
        return s.to_owned();
    }
    let keep = usize::try_from(n - 1).unwrap_or(0);
    let mut out: String = s.chars().take(keep).collect();
    out.push('…');
    out
}

fn room(n: i64) -> i64 {
    ((BOX - 32) * 10 - 72 * n) / 66
}

struct Style {
    border: &'static str,
    fill: &'static str,
    dash: &'static str,
    mark: &'static str,
}

fn style(state: &str) -> Style {
    match state {
        "new" => Style {
            border: "#1a7f37",
            fill: "#e6f4ea",
            dash: "",
            mark: "＋ ",
        },
        "removed" => Style {
            border: "#cf222e",
            fill: "#fde8e8",
            dash: " stroke-dasharray=\"6 4\"",
            mark: "－ ",
        },
        "changed" => Style {
            border: "#9a6700",
            fill: "#fff8e1",
            dash: "",
            mark: "～ ",
        },
        _ => Style {
            border: "#8c959f",
            fill: "#f6f8fa",
            dash: " stroke-dasharray=\"6 4\"",
            mark: "",
        },
    }
}

/// The text attribute that strikes a removed name through.
const STRIKE: &str = " text-decoration=\"line-through\"";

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
                format!("{}  {}", c.detail, c.kind)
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

fn draw_box(out: &mut String, t: &mut Table, x: i64, y: i64) {
    let st = style(&t.state);
    let h = HEAD + ROW * t.rows();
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
    put!(out, "<rect x=\"{x}\" y=\"{y}\" width=\"{BOX}\" height=\"{h}\" rx=\"8\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\"{}/>\n", st.border, st.dash);
    put!(
        out,
        "<line x1=\"{x}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\"/>\n",
        y + HEAD,
        x + BOX,
        y + HEAD,
        st.border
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
        x + 10,
        y + 20,
        esc(&cut(&format!("{}{}{note}", st.mark, t.name), 38))
    );
    let mut ry = y + HEAD;
    let table_state = t.state.clone();
    for c in t.columns.iter_mut().filter(|c| c.state != "gone") {
        c.y = Some(ry + ROW / 2);
        let (bg, left, right, strike) = cells(&table_state, c);
        if !bg.is_empty() {
            put!(
                out,
                "<rect x=\"{}\" y=\"{ry}\" width=\"{}\" height=\"{ROW}\" fill=\"{bg}\"/>\n",
                x + 1,
                BOX - 2
            );
        }
        let left = cut(&left, 19);
        put!(
            out,
            "<text x=\"{}\" y=\"{}\" class=\"c\"{strike}>{}</text>\n",
            x + 10,
            ry + 15,
            esc(&left)
        );
        put!(
            out,
            "<text x=\"{}\" y=\"{}\" class=\"t\" text-anchor=\"end\"{strike}>{}</text>\n",
            x + BOX - 10,
            ry + 15,
            esc(&cut(&right, room(chars(&left))))
        );
        ry += ROW;
    }
    if table_state == "context" {
        put!(
            out,
            "<text x=\"{}\" y=\"{}\" class=\"t\">… unchanged columns</text>\n",
            x + 10,
            ry + 15
        );
    }
}

fn base_table(refers: &str) -> &str {
    refers.split('.').next().unwrap_or(refers)
}

fn levels(db: &mut Database) {
    let n = i64::try_from(db.tables.len()).unwrap_or(0);
    for t in &mut db.tables {
        t.level = 0;
    }
    for _ in 0..db.tables.len() {
        for k in 0..db.tables.len() {
            if db.tables[k].shown() {
                db.tables[k].level = level_of(db, k, n);
            }
        }
    }
}

/// Table `k`'s level: one past each shown table it refers to or was renamed from, below `n`.
fn level_of(db: &Database, k: usize, n: i64) -> i64 {
    let t = &db.tables[k];
    let mut level = t.level;
    let mut raise = |up: i64| {
        if level < up && up < n {
            level = up;
        }
    };
    for c in t.columns.iter().filter(|c| c.state != "gone") {
        if let Some(rk) = referenced(db, c).filter(|rk| *rk != k && db.tables[*rk].shown()) {
            raise(db.tables[rk].level + 1);
        }
    }
    if let Some(ok) = t.renamed.filter(|ok| db.tables[*ok].state != "gone") {
        raise(db.tables[ok].level + 1);
    }
    level
}

/// The table a column refers to, by index.
fn referenced(db: &Database, c: &Column) -> Option<usize> {
    let r = c.refers.as_ref()?;
    db.tables.iter().position(|t| t.name == base_table(r))
}

/// The diagram for fact rows in item order; `net` draws the shift's net change and names items.
/// `None` when no table is left to draw.
#[must_use]
pub fn diagram(facts: &[Fact], net: bool) -> Option<String> {
    let mut m = Model {
        dbs: Vec::new(),
        net,
    };
    for f in facts {
        let f: Fact = f
            .clone()
            .map(|v| v.strip_suffix('\r').map(str::to_owned).unwrap_or(v));
        if f[2].is_empty() {
            continue;
        }
        let db = if f[1].is_empty() {
            "database".to_owned()
        } else {
            f[1].clone()
        };
        if f[4].is_empty() {
            m.table_row(&db, &f[2], &f[3]);
        } else {
            m.column_row(&db, &f[2], &f);
        }
    }
    if !m.dbs.iter().any(|d| d.tables.iter().any(Table::shown)) {
        return None;
    }
    for db in &mut m.dbs {
        levels(db);
    }
    Some(render(&mut m))
}

fn render(m: &mut Model) -> String {
    let (mut top, mut maxlvl) = (EDGE, 0);
    let many = m.dbs.len() > 1;
    let mut heads: Vec<(String, i64)> = Vec::new();
    for db in &mut m.dbs {
        if !db.tables.iter().any(Table::shown) {
            continue;
        }
        if many {
            heads.push((db.name.clone(), top));
            top += DBHEAD;
        }
        let mut stack = vec![top; db.tables.len() + 1];
        let mut bottom = top;
        for t in db.tables.iter_mut().filter(|t| t.shown()) {
            let l = usize::try_from(t.level).unwrap_or(0);
            maxlvl = maxlvl.max(t.level);
            t.at = Some((EDGE + t.level * GAPX, stack[l]));
            stack[l] += HEAD + ROW * t.rows() + GAPY;
            bottom = bottom.max(stack[l]);
        }
        top = bottom;
    }
    let (width, height) = (EDGE + maxlvl * GAPX + BOX + EDGE, top - GAPY + EDGE);
    let mut out = String::new();
    put!(out, "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" role=\"img\" aria-label=\"Database changes\">\n");
    out.push_str("<style>.h{font:600 13px system-ui,-apple-system,'Segoe UI',sans-serif;fill:#1f2328}.c{font:12px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;fill:#1f2328}.t{font:11px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;fill:#57606a}.d{font:600 13px system-ui,-apple-system,'Segoe UI',sans-serif;fill:#57606a}</style>\n");
    put!(
        out,
        "<rect width=\"{width}\" height=\"{height}\" fill=\"#ffffff\"/>\n"
    );
    for (name, y) in &heads {
        put!(
            out,
            "<text x=\"{EDGE}\" y=\"{}\" class=\"d\">{}</text>\n",
            y + 18,
            esc(name)
        );
    }
    for db in &mut m.dbs {
        for t in &mut db.tables {
            if let Some((x, y)) = t.at {
                draw_box(&mut out, t, x, y);
            }
        }
    }
    for db in &m.dbs {
        links(&mut out, db);
    }
    out.push_str("</svg>\n");
    out
}

/// Relationships and renames, drawn over the boxes' edges.
fn links(out: &mut String, db: &Database) {
    for (k, t) in db.tables.iter().enumerate() {
        let Some((x, y)) = t.at else { continue };
        if let Some((ox, oy)) = t.renamed.and_then(|ok| db.tables[ok].at) {
            put!(out, "<path d=\"M{} {} C{} {} {} {} {} {}\" fill=\"none\" stroke=\"#9a6700\" stroke-width=\"1.5\" stroke-dasharray=\"4 3\"/>\n", ox + BOX, oy + 15, ox + BOX + 12, oy + 15, x - 12, y + 15, x - 4, y + 15);
            put!(
                out,
                "<path d=\"M{x} {} l-6 -4 v8 z\" fill=\"#9a6700\"/>\n",
                y + 15
            );
        }
        for c in t.columns.iter().filter(|c| c.state != "gone") {
            if let Some(rk) = referenced(db, c).filter(|rk| *rk != k) {
                column_link(out, t, c, x, &db.tables[rk]);
            }
        }
    }
}

/// The relationship from column `c` of table `t`, its box at `x`, to the table it refers to.
fn column_link(out: &mut String, t: &Table, c: &Column, x: i64, target: &Table) {
    let Some((rx, ryy)) = target.at else {
        return;
    };
    let rc = c
        .refers
        .as_deref()
        .and_then(|r| r.split_once('.'))
        .map_or("", |(_, rest)| rest);
    let sy = if rc.is_empty() {
        ryy + HEAD / 2
    } else {
        target
            .columns
            .iter()
            .find(|o| o.name == rc)
            .and_then(|o| o.y)
            .unwrap_or(ryy + HEAD / 2)
    };
    let ey = c.y.unwrap_or(0);
    let (mut sx, mut ex) = (rx + BOX, x);
    if sx > ex {
        sx = rx;
        ex = x + BOX;
    }
    let (colour, dash) = link_style(t, c, target);
    let dir: i64 = if ex >= sx { 1 } else { -1 };
    // Half the distance, as awk divides it: a half pixel is cut off when printed.
    let doubled = ((ex - sx) * dir).max(60);
    let bend = |base: i64, sign: i64| i64::midpoint(2 * base, sign * dir * doubled);
    put!(out, "<path d=\"M{sx} {sy} C{} {sy} {} {ey} {ex} {ey}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"1.5\"{dash}/>\n", bend(sx, 1), bend(ex, -1));
    put!(out, "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{colour}\" stroke-width=\"1.5\"/>\n", sx + dir * 6, sy - 6, sx + dir * 6, sy + 6);
    let foot = ex - dir * 10;
    put!(out, "<path d=\"M{foot} {ey} L{ex} {} M{foot} {ey} L{ex} {ey} M{foot} {ey} L{ex} {}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"1.5\"/>\n", ey - 6, ey + 6);
}

/// A relationship's colour and dash: green when it is new, red and dashed when either end is
/// removed, grey otherwise.
fn link_style(t: &Table, c: &Column, target: &Table) -> (&'static str, &'static str) {
    if c.state == "removed" || t.state == "removed" || target.state == "removed" {
        return ("#cf222e", " stroke-dasharray=\"6 4\"");
    }
    if c.state == "added" || t.state == "new" {
        return ("#1a7f37", "");
    }
    ("#8c959f", "")
}
