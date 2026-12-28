//! The database diagram, drawn from the facts each item that changes a database writes in its
//! receipt's folder (`database.md`): one Markdown table of Database, Table, Change, Column, Type,
//! Detail and References. Per item it shows that item's change; for the shift it shows the net
//! change across every item and names the item behind each mark. The model writes the facts;
//! Nightshift draws.

mod draw;
mod layout;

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
        let cells = crate::table_cells::split(inner);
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
}

#[derive(Default, Clone)]
struct Table {
    name: String,
    state: String,
    note: String,
    renamed: Option<usize>,
    columns: Vec<Column>,
}

impl Table {
    fn shown(&self) -> bool {
        !self.state.is_empty() && self.state != "gone"
    }

    /// The columns left to draw, by index.
    fn drawn(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.columns.len()).filter(|i| self.columns[*i].state != "gone")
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

/// The table a column refers to, by index.
fn referenced(db: &Database, c: &Column) -> Option<usize> {
    let r = c.refers.as_ref()?;
    let base = r.split('.').next().unwrap_or(r);
    db.tables.iter().position(|t| t.name == base)
}

/// The name a database is drawn under: one written without its engine in one row and with it in
/// another, `app` and `app (Postgres)`, is one database.
fn full_name<'a>(names: &[&'a str], name: &'a str) -> &'a str {
    let with_engine = |n: &str| {
        n.strip_prefix(name)
            .is_some_and(|rest| rest.starts_with(" ("))
    };
    let mut fuller = names.iter().copied().filter(|n| with_engine(n));
    match (fuller.next(), fuller.next()) {
        (Some(only), None) => only,
        _ => name,
    }
}

/// The database a fact names, or the word for one it leaves out.
fn database_of(fact: &Fact) -> &str {
    let name = fact[1].trim_end_matches('\r');
    if name.is_empty() {
        "database"
    } else {
        name
    }
}

/// Every database the fact rows name, with what they say changed in it.
fn databases(facts: &[Fact], net: bool) -> Vec<Database> {
    let mut m = Model {
        dbs: Vec::new(),
        net,
    };
    let mut names: Vec<&str> = facts.iter().map(database_of).collect();
    names.sort_unstable();
    names.dedup();
    for f in facts {
        let db = full_name(&names, database_of(f));
        let f: Fact = f
            .clone()
            .map(|v| v.strip_suffix('\r').map(str::to_owned).unwrap_or(v));
        if f[2].is_empty() {
            continue;
        }
        if f[4].is_empty() {
            m.table_row(db, &f[2], &f[3]);
        } else {
            m.column_row(db, &f[2], &f);
        }
    }
    m.dbs
}

/// The diagram for fact rows in item order; `net` draws the shift's net change and names items.
/// `None` when no table is left to draw.
#[must_use]
pub fn diagram(facts: &[Fact], net: bool) -> Option<String> {
    draw::picture(&databases(facts, net))
}
