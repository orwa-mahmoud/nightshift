//! Where the tables of one database stand and which way the lines between them run. Tables stand in
//! columns, each to the right of every table it is linked with that was placed before it. A line
//! runs only in the gaps between columns; where it passes a column, the column leaves it a slot of
//! its own, so no line ever crosses a box.

use super::{referenced, Column, Database, Table};

pub(super) const BOX: i64 = 360;
pub(super) const HEAD: i64 = 33;
pub(super) const ROW: i64 = 22;
/// The room under a box. With `HEAD` and `ROW` it keeps every row of a column on one step of `ROW`,
/// and every second column stands half a step lower, so a line that leaves a row on the left never
/// lies on one that reaches a row on the right.
const GAP: i64 = 33;
const LANE: i64 = 12;
/// The room for a line's end beside a box, on each side of a gap.
const END: i64 = 22;
/// How far two lines that leave one row for different reasons stand apart.
const APART: i64 = 5;
/// The most columns the tables are spread over before a chain of references needs more.
const SPREAD: usize = 5;
/// The shape aimed for: a column of tables this many pixels high per column squared is about half
/// as high as the whole is wide.
const SHAPE: i64 = 240;

pub(super) fn num(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// Why two tables are joined, which decides how the line looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Look {
    New,
    Removed,
    Kept,
    Renamed,
}

/// One end of a line: a table, and the column it is about; none for the table as a whole.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct End {
    pub table: usize,
    pub column: Option<usize>,
}

struct Link {
    /// The table referred to, or the old name of a renamed one.
    from: End,
    to: End,
    look: Look,
}

/// Every line that leaves one end for one reason, drawn as one trunk with a branch to each table.
pub(super) struct Net {
    pub from: End,
    pub to: Vec<End>,
    pub look: Look,
    /// Drawn from the table that refers to the one it refers to, since that one stands to its right.
    pub turned: bool,
    /// The height it leaves each column at, by column, from its first.
    carry: Vec<i64>,
    /// Where it runs up or down in each gap it crosses, from its first.
    lanes: Vec<i64>,
    first: usize,
    last: usize,
}

/// One database laid out from its own top left corner.
pub(super) struct Layout {
    /// Each table's corner, by index; none for a table that is not drawn.
    pub at: Vec<Option<(i64, i64)>>,
    pub nets: Vec<Net>,
    pub width: i64,
    pub height: i64,
    x: Vec<i64>,
}

/// One branch of a net: the points it turns at, from its start to its table.
pub(super) type Branch = Vec<(i64, i64)>;

pub(super) fn height(t: &Table) -> i64 {
    HEAD + ROW * (num(t.drawn().count()) + i64::from(t.state == "context"))
}

fn look(t: &Table, c: &Column, target: &Table) -> Look {
    if c.state == "removed" || t.state == "removed" || target.state == "removed" {
        Look::Removed
    } else if c.state == "added" || t.state == "new" {
        Look::New
    } else {
        Look::Kept
    }
}

fn links(db: &Database) -> Vec<Link> {
    let mut out = Vec::new();
    for (k, t) in db.tables.iter().enumerate().filter(|(_, t)| t.shown()) {
        if let Some(old) = t.renamed.filter(|old| db.tables[*old].shown()) {
            out.push(Link {
                from: End {
                    table: old,
                    column: None,
                },
                to: End {
                    table: k,
                    column: None,
                },
                look: Look::Renamed,
            });
        }
        for i in t.drawn() {
            let c = &t.columns[i];
            let Some(rk) = referenced(db, c).filter(|rk| *rk != k && db.tables[*rk].shown()) else {
                continue;
            };
            let target = &db.tables[rk];
            let name = c
                .refers
                .as_deref()
                .and_then(|r| r.split_once('.'))
                .map(|(_, name)| name);
            out.push(Link {
                from: End {
                    table: rk,
                    column: target
                        .drawn()
                        .find(|i| Some(target.columns[*i].name.as_str()) == name),
                },
                to: End {
                    table: k,
                    column: Some(i),
                },
                look: look(t, c, target),
            });
        }
    }
    out
}

/// The tables to draw, each after the ones it refers to, those with no link last.
fn order(db: &Database, links: &[Link]) -> Vec<usize> {
    fn visit(k: usize, links: &[Link], seen: &mut [bool], out: &mut Vec<usize>) {
        if std::mem::replace(&mut seen[k], true) {
            return;
        }
        for link in links.iter().filter(|l| l.to.table == k) {
            visit(link.from.table, links, seen, out);
        }
        out.push(k);
    }
    let mut seen = vec![false; db.tables.len()];
    let mut out = Vec::new();
    let linked = |k: usize| links.iter().any(|l| l.from.table == k || l.to.table == k);
    let shown = || (0..db.tables.len()).filter(|k| db.tables[*k].shown());
    for k in shown()
        .filter(|k| linked(*k))
        .chain(shown().filter(|k| !linked(*k)))
    {
        visit(k, links, &mut seen, &mut out);
    }
    out
}

/// The column each table stands in: right of every linked table already placed, and in the first
/// column there with room, so a table many others refer to does not make one endless column.
fn columns(db: &Database, links: &[Link]) -> Vec<Option<usize>> {
    let order = order(db, links);
    let room = |k: usize| height(&db.tables[k]) + GAP;
    let total: i64 = order.iter().map(|k| room(*k)).sum();
    let spread = (1..SPREAD)
        .find(|n| num(*n) * num(*n) * SHAPE >= total)
        .unwrap_or(SPREAD);
    let tallest = order.iter().map(|k| room(*k)).max().unwrap_or(0);
    let limit = tallest.max(total / num(spread) + tallest / 2);
    let mut full = vec![0; spread];
    let mut out: Vec<Option<usize>> = vec![None; db.tables.len()];
    for k in order {
        let near: Vec<usize> = links
            .iter()
            .filter_map(|l| match (l.from.table == k, l.to.table == k) {
                (true, _) => Some(l.to.table),
                (_, true) => Some(l.from.table),
                _ => None,
            })
            .collect();
        let after = near.iter().filter_map(|n| out[*n]).max();
        let column = if near.is_empty() {
            (0..full.len()).min_by_key(|c| full[*c]).unwrap_or(0)
        } else {
            let first = after.map_or(0, |c| c + 1);
            (first..full.len())
                .find(|c| full[*c] + room(k) <= limit)
                .unwrap_or_else(|| first.max(full.len()))
        };
        if column >= full.len() {
            full.resize(column + 1, 0);
        }
        full[column] += room(k);
        out[k] = Some(column);
    }
    out
}

fn nets(links: Vec<Link>, column: &[Option<usize>]) -> Vec<Net> {
    let col = |e: End| column[e.table].unwrap_or(0);
    let mut out: Vec<Net> = Vec::new();
    for link in links {
        let turned = col(link.from) > col(link.to);
        let (from, to) = if turned {
            (link.to, link.from)
        } else {
            (link.from, link.to)
        };
        let same = |n: &&mut Net| n.from == from && n.look == link.look && n.turned == turned;
        if let Some(net) = out.iter_mut().find(same) {
            net.to.push(to);
            net.last = net.last.max(col(to));
        } else {
            out.push(Net {
                from,
                to: vec![to],
                look: link.look,
                turned,
                carry: Vec::new(),
                lanes: Vec::new(),
                first: col(from),
                last: col(to),
            });
        }
    }
    out
}

/// What stands in a column: a table, or the slot a line passes through.
#[derive(Clone, Copy)]
enum Item {
    Table(usize),
    Pass(usize),
}

impl Net {
    /// The height it leaves column `c` at.
    fn leaves(&self, c: usize) -> i64 {
        self.carry[c - self.first]
    }

    fn crosses(&self, gap: usize) -> bool {
        self.first <= gap && gap < self.last
    }
}

/// The height of the row an end is about, for a table whose top is at `top`.
fn level(db: &Database, end: End, top: i64) -> i64 {
    let row = end
        .column
        .and_then(|c| db.tables[end.table].drawn().position(|i| i == c));
    row.map_or(top + ROW, |row| top + HEAD + ROW * num(row) + ROW / 2)
}

/// Stack column `c`, each table near the lines that reach it, and note where each line leaves it.
fn stack(db: &Database, c: usize, column: &[Option<usize>], nets: &mut [Net], tops: &mut [i64]) {
    let mut items: Vec<(i64, Item)> = Vec::new();
    for k in (0..column.len()).filter(|k| column[*k] == Some(c)) {
        let reach: Vec<i64> = nets
            .iter()
            .filter(|n| n.to.iter().any(|e| e.table == k))
            .map(|n| n.leaves(c - 1))
            .collect();
        let near = if reach.is_empty() {
            i64::MAX
        } else {
            reach.iter().sum::<i64>() / num(reach.len())
        };
        items.push((near, Item::Table(k)));
    }
    for (i, n) in nets
        .iter()
        .enumerate()
        .filter(|(_, n)| n.first < c && c < n.last)
    {
        items.push((n.leaves(c - 1), Item::Pass(i)));
    }
    items.sort_by_key(|(near, _)| *near);
    let mut y = num(c % 2) * ROW / 2;
    for (_, item) in items {
        match item {
            Item::Pass(i) => {
                nets[i].carry.push(y);
                y += ROW;
            }
            Item::Table(k) => {
                tops[k] = y;
                y += height(&db.tables[k]) + GAP;
            }
        }
    }
    let mut left: Vec<End> = Vec::new();
    for net in nets.iter_mut().filter(|n| n.first == c) {
        // The first line of a row leaves its middle, the next just under it, then just over it.
        let nudge = match left.iter().filter(|e| **e == net.from).count() % 3 {
            0 => 0,
            1 => APART,
            _ => -APART,
        };
        left.push(net.from);
        net.carry
            .push(level(db, net.from, tops[net.from.table]) + nudge);
    }
}

/// A net in one gap: the height it comes in at and those it goes out at.
struct Crossing {
    net: usize,
    comes: i64,
    goes: Vec<i64>,
}

impl Crossing {
    fn spans(&self, y: i64) -> bool {
        let low = self.goes.iter().copied().fold(self.comes, i64::min);
        let high = self.goes.iter().copied().fold(self.comes, i64::max);
        low < y && y < high
    }

    /// How many times the two cross with this one's lane to the left.
    fn crossings(&self, right: &Self) -> usize {
        usize::from(self.spans(right.comes)) + self.goes.iter().filter(|y| right.spans(**y)).count()
    }
}

/// The nets of one gap, left to right, with neighbours swapped while that saves a crossing.
fn lanes(mut gap: Vec<Crossing>) -> Vec<usize> {
    gap.sort_by_key(|c| c.comes);
    for _ in 0..gap.len() {
        for i in 1..gap.len() {
            if gap[i].crossings(&gap[i - 1]) < gap[i - 1].crossings(&gap[i]) {
                gap.swap(i - 1, i);
            }
        }
    }
    gap.into_iter().map(|c| c.net).collect()
}

pub(super) fn lay_out(db: &Database) -> Layout {
    let links = links(db);
    let column = columns(db, &links);
    let count = column.iter().flatten().max().map_or(0, |c| c + 1);
    let mut nets = nets(links, &column);
    let mut tops = vec![0; db.tables.len()];
    for c in 0..count {
        stack(db, c, &column, &mut nets, &mut tops);
    }
    let mut x = vec![0];
    for gap in 0..count.saturating_sub(1) {
        let start = x[gap] + BOX + END;
        let crossing = nets.iter().enumerate().filter(|(_, n)| n.crosses(gap));
        let order = lanes(
            crossing
                .map(|(i, n)| Crossing {
                    net: i,
                    comes: n.leaves(gap),
                    goes: n
                        .to
                        .iter()
                        .filter(|e| column[e.table] == Some(gap + 1))
                        .map(|e| level(db, *e, tops[e.table]))
                        .chain((gap + 1 < n.last).then(|| n.leaves(gap + 1)))
                        .collect(),
                })
                .collect(),
        );
        for (lane, net) in order.iter().enumerate() {
            nets[*net].lanes.push(start + LANE * num(lane));
        }
        x.push(start + LANE * num(order.len().saturating_sub(1)) + END);
    }
    let at: Vec<Option<(i64, i64)>> = (0..db.tables.len())
        .map(|k| column[k].map(|c| (x[c], tops[k])))
        .collect();
    let bottoms = (0..at.len()).filter_map(|k| at[k].map(|(_, y)| y + height(&db.tables[k])));
    let passes = nets.iter().flat_map(|n| n.carry.iter().copied());
    Layout {
        height: bottoms.chain(passes).max().unwrap_or(0),
        width: x[count.saturating_sub(1)] + BOX,
        at,
        nets,
        x,
    }
}

impl Layout {
    /// The points net `n` turns at on its way to `to`.
    pub(super) fn branch(&self, db: &Database, n: &Net, to: End) -> Branch {
        let (tx, ty) = self.at[to.table].unwrap_or_default();
        let mut y = n.leaves(n.first);
        let mut out = vec![(self.x[n.first] + BOX, y)];
        for (i, lane) in n.lanes.iter().enumerate() {
            let next = n.first + i + 1;
            let arrives = self.x[next] == tx;
            let goes = if arrives {
                level(db, to, ty)
            } else {
                n.leaves(next)
            };
            out.extend([(*lane, y), (*lane, goes)]);
            y = goes;
            if arrives {
                break;
            }
        }
        out.push((tx, y));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{databases, rows};

    /// Tables that refer to each other across columns, in a circle, to themselves and to one renamed.
    const FACTS: &str = "| Database | Table | Change | Column | Type | Detail | References |\n| --- | --- | --- | --- | --- | --- | --- |\n\
| app | tenants | new | | | | |\n| app | tenants | added | id | uuid | primary key | |\n| app | tenants | added | owner_id | uuid | | users.id |\n\
| app | users | new | | | | |\n| app | users | added | id | uuid | primary key | |\n| app | users | added | tenant_id | uuid | | tenants.id |\n| app | users | added | invited_by | uuid | | users.id |\n\
| app | orders | changed | | | | |\n| app | orders | added | user_id | uuid | | users.id |\n| app | orders | added | tenant_id | uuid | | tenants.id |\n| app | orders | removed | old_user | uuid | | users.id |\n\
| app | lines | new | | | | |\n| app | lines | added | order_id | uuid | | orders.id |\n| app | lines | added | tenant_id | uuid | | tenants.id |\n| app | lines | added | product_id | uuid | | products.id |\n\
| app | products | renamed from goods | | | | |\n| app | products | added | tenant_id | uuid | | tenants.id |\n| app | notes | new | | | | |\n| app | notes | added | body | text | | |\n";

    #[test]
    fn no_line_runs_through_a_table_and_no_table_covers_another() {
        let all = databases(&rows("1", FACTS), true);
        let db = all.first().expect("the database");
        let l = lay_out(db);
        let boxes: Vec<(i64, i64, i64)> = (0..db.tables.len())
            .filter_map(|k| l.at[k].map(|(x, y)| (x, y, y + height(&db.tables[k]))))
            .collect();
        assert!(boxes.len() >= 6, "every table is drawn");
        for (i, (x, top, bottom)) in boxes.iter().enumerate() {
            for (ox, otop, obottom) in &boxes[i + 1..] {
                assert!(x != ox || bottom <= otop || obottom <= top);
            }
        }
        let branches = l
            .nets
            .iter()
            .flat_map(|n| n.to.iter().map(|to| l.branch(db, n, *to)));
        let mut lines = 0;
        for points in branches {
            lines += 1;
            for (a, b) in points.iter().zip(&points[1..]) {
                for (x, top, bottom) in &boxes {
                    let across = a.0.min(b.0) < x + BOX && a.0.max(b.0) > *x;
                    let down = a.1.min(b.1) < *bottom && a.1.max(b.1) > *top;
                    assert!(!(across && down), "{a:?} to {b:?} runs through {x}, {top}");
                }
            }
        }
        assert!(lines >= 7, "every reference to another table has its line");
    }
}
