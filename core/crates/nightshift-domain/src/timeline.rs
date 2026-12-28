//! The receipts index timeline: one row per item, each session a piece in its model's colour.
//! Pieces that follow each other share a line and run on to the next start; pieces that overlap
//! take the next line. A coordinator's closing tick after an agent worked the item is not drawn,
//! but its time and tokens count toward its model's legend total. Positions are integer
//! hundredths of a pixel; the shift's span fills a plot 600 pixels wide.

use std::fmt::Write as _;

use crate::receipts_index::Interval;
use crate::time_states::{self, Claim, Session, State, Stretch};

/// The legend counts in minutes, so a state that lasted less than one is left out of it.
const MINUTE: i64 = 60;

fn dur(s: i64) -> String {
    match s {
        ..60 => format!("{s}s"),
        60..3600 => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}h {}m", s / 3600, (s % 3600) / 60),
    }
}

fn legtime(s: i64) -> String {
    format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
}

/// How long a state lasted by the clock, and over all agents where several were in it at once.
fn state_totals(wall: i64, worker: i64) -> String {
    let (clock, all) = (legtime(wall), legtime(worker));
    if clock == all {
        return clock;
    }
    format!("{clock} on the clock · {all} over all agents")
}

fn px(h: i64) -> String {
    let h = h.max(0);
    format!("{}.{:02}", h / 100, h % 100)
}

fn model_name(host: &str, agent: bool) -> String {
    if host.is_empty() {
        return String::new();
    }
    for part in host.split('+') {
        let m = part.split('/').nth(1).unwrap_or("");
        if !m.is_empty() && m != "-" && m != "unknown" {
            return crate::model_names::shown(m);
        }
    }
    let h = host
        .split('+')
        .next()
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("");
    if h == "-" || h == "unknown" || !agent {
        String::new()
    } else {
        h.to_owned()
    }
}

/// The model colours: family keys and colours, and the fallback.
pub struct Colours {
    keys: Vec<(String, String)>,
    fallback: String,
}

impl Colours {
    /// Read `model-colours.tsv`.
    #[must_use]
    pub fn read(text: &str) -> Self {
        let mut c = Self {
            keys: Vec::new(),
            fallback: "#6B7280".to_owned(),
        };
        for line in text.split_terminator('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let a: Vec<&str> = line.split('\t').collect();
            if a.len() < 2 || a[0].is_empty() {
                continue;
            }
            if a[0] == "default" {
                a[1].clone_into(&mut c.fallback);
            } else {
                c.keys.push((a[0].to_lowercase(), a[1].to_owned()));
            }
        }
        c
    }

    fn of(&self, name: &str) -> &str {
        let low = name.to_lowercase();
        let mut best = (self.fallback.as_str(), 0);
        for (k, v) in &self.keys {
            if low.contains(k.as_str()) && k.len() > best.1 {
                best = (v, k.len());
            }
        }
        best.0
    }
}

fn scale(n: i64) -> String {
    crate::session_words::scale(&n.max(0).to_string())
}

fn hhmm(epoch: i64, tzoff: i64) -> String {
    let sod = (epoch + tzoff).rem_euclid(86_400);
    format!("{:02}:{:02}", sod / 3600, (sod % 3600) / 60)
}

fn step_of(span: i64) -> i64 {
    const STEPS: [i64; 11] = [
        60, 300, 600, 900, 1800, 3600, 7200, 10_800, 21_600, 43_200, 86_400,
    ];
    STEPS
        .iter()
        .copied()
        .find(|s| span <= s * 10)
        .unwrap_or(86_400)
}

fn count(v: &str) -> Option<i64> {
    (!v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())).then(|| v.parse().unwrap_or(0))
}

struct Piece {
    s: i64,
    e: i64,
    d: i64,
    name: String,
    /// The host and model of the session, as `host/model`.
    host: String,
    /// Who held it and when, as the time states count it.
    session: Option<Session>,
    tin: Option<i64>,
    tout: Option<i64>,
}

#[derive(Default)]
struct Model {
    work: i64,
    tin: i64,
    tout: i64,
    tin_ok: bool,
    tout_ok: bool,
    listed: bool,
}

struct Item {
    label: String,
    s: i64,
    e: i64,
    pieces: Vec<usize>,
    lanes: Vec<Vec<usize>>,
}

impl Item {
    /// Its name as the picture shows it: without the marks Markdown gives code and bold words.
    fn shown(&self) -> String {
        self.label.replace("**", "").replace('`', "")
    }
}

/// A session's tokens in (fresh, cache written and cache read together) and out, each `None`
/// when the record does not carry it.
fn tokens(r: &Interval) -> (Option<i64>, Option<i64>) {
    let ins: Vec<i64> = [&r.input, &r.cache_write, &r.cache_read]
        .iter()
        .filter_map(|v| count(v))
        .collect();
    (
        (!ins.is_empty()).then(|| ins.iter().sum()),
        count(&r.output),
    )
}

/// The chart and its summary. `None` when no session has a span; the chart is `None` when every
/// session is a closing tick.
#[must_use]
pub fn timeline(
    rows: &[Interval],
    states: Option<&[Claim]>,
    colours: &Colours,
    tzoff: i64,
    shift: &str,
    date: &str,
) -> Option<(Option<String>, String)> {
    let valid: Vec<&Interval> = rows
        .iter()
        .filter(|r| count(&r.start).is_some() && count(&r.end).is_some())
        .collect();
    if valid.is_empty() {
        return None;
    }
    let has_other: Vec<&str> = valid
        .iter()
        .filter(|r| r.role == "other")
        .map(|r| r.label.as_str())
        .collect();
    let mut items: Vec<Item> = Vec::new();
    let mut models: Vec<(String, Model)> = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    for r in &valid {
        let (s, e) = (count(&r.start).unwrap_or(0), count(&r.end).unwrap_or(0));
        let ix = item_index(&mut items, &r.label, s, e);
        let book =
            has_other.contains(&r.label.as_str()) && r.role == "owner" && r.ended == "ticked";
        let mut name = model_name(&r.host, r.role == "other");
        if name.is_empty() {
            "unknown".clone_into(&mut name);
        }
        let (tin, tout) = tokens(r);
        model_slot(&mut models, &name).add(r, book, tin, tout);
        if book {
            continue;
        }
        items[ix].pieces.push(pieces.len());
        pieces.push(Piece {
            s,
            e,
            d: if e <= s { s + 60 } else { e },
            name,
            host: r.host.clone(),
            session: r.session(),
            tin,
            tout,
        });
    }
    for it in &mut items {
        it.e = it.e.max(it.s + MINUTE);
    }
    let summary = summary(&valid);
    if pieces.is_empty() {
        return Some((None, summary));
    }
    let mut listed: Vec<(&String, &Model)> = models
        .iter()
        .filter(|(_, m)| m.listed)
        .map(|(n, m)| (n, m))
        .collect();
    // Longest token total first, then the name.
    listed.sort_by(|a, b| b.1.tin.cmp(&a.1.tin).then_with(|| a.0.cmp(b.0)));
    lay_out(&mut items, &mut pieces);
    let lanes = states.map(|claims| state_lanes(&items, &pieces, claims));
    let chart = Chart {
        items: &items,
        pieces: &pieces,
        lanes: lanes.as_deref(),
        claims: states.unwrap_or_default(),
        legend: &listed,
        colours,
        tzoff,
        shift,
        date,
    };
    Some((Some(chart.draw()), summary))
}

/// The index of the item `label`, widened to take in `s`..`e`, added when it is new.
fn item_index(items: &mut Vec<Item>, label: &str, s: i64, e: i64) -> usize {
    if let Some(ix) = items.iter().position(|it| it.label == label) {
        items[ix].s = items[ix].s.min(s);
        items[ix].e = items[ix].e.max(e);
        return ix;
    }
    items.push(Item {
        label: label.to_owned(),
        s,
        e,
        pieces: Vec::new(),
        lanes: Vec::new(),
    });
    items.len() - 1
}

/// The legend entry of model `name`, added when it is new.
fn model_slot<'a>(models: &'a mut Vec<(String, Model)>, name: &str) -> &'a mut Model {
    let at = models
        .iter()
        .position(|(n, _)| n == name)
        .unwrap_or_else(|| {
            models.push((name.to_owned(), Model::default()));
            models.len() - 1
        });
    &mut models[at].1
}

impl Model {
    /// Adds one session's working time and tokens; a booked closing tick with no tokens stays
    /// out of the legend.
    fn add(&mut self, r: &Interval, book: bool, tin: Option<i64>, tout: Option<i64>) {
        if !book || tin.unwrap_or(0) + tout.unwrap_or(0) > 0 {
            self.listed = true;
        }
        self.work += count(&r.work).unwrap_or(0);
        if let Some(t) = tin {
            self.tin += t;
            self.tin_ok = true;
        }
        if let Some(t) = tout {
            self.tout += t;
            self.tout_ok = true;
        }
    }
}

/// How long the sessions took by the clock, and, where several worked at once, how long they worked
/// in all and how many there were at most.
fn summary(rows: &[&Interval]) -> String {
    let worked: Vec<(i64, i64, i64)> = rows
        .iter()
        .filter_map(|r| {
            Some((
                count(&r.start)?,
                count(&r.end)?,
                count(&r.work).unwrap_or(0),
            ))
        })
        .collect();
    let spans: Vec<(i64, i64)> = worked.iter().map(|(s, e, _)| (*s, *e)).collect();
    let took = crate::spans::covered(&spans);
    let total: i64 = worked.iter().map(|(_, _, work)| work).sum();
    let peak = worked
        .iter()
        .filter(|(s, e, work)| *work > 0 && e > s)
        .map(|(at, _, _)| {
            worked
                .iter()
                .filter(|(s, e, work)| *work > 0 && s <= at && e > at)
                .count()
        })
        .max()
        .unwrap_or(0);
    let mut out = format!("Took {}.", dur(took));
    if peak > 1 {
        put!(
            out,
            " The sessions worked {} in all, at most {peak} at once.",
            dur(total)
        );
    }
    out.push_str("\nOn the chart, in includes cached context re-read on every turn.");
    out
}

fn lay_out(items: &mut [Item], pieces: &mut [Piece]) {
    for it in items.iter_mut() {
        let mut order = it.pieces.clone();
        order.sort_by(|&a, &b| {
            let (pa, pb) = (&pieces[a], &pieces[b]);
            pa.s.cmp(&pb.s)
                .then(pa.d.cmp(&pb.d))
                .then_with(|| pa.name.cmp(&pb.name))
                .then(a.cmp(&b))
        });
        place_in_lanes(&mut it.lanes, &order, pieces);
        for lane in &it.lanes {
            stretch_to_next(lane, pieces);
        }
    }
}

/// Puts each piece, in `order`, in the first lane free by its start, or a new lane.
fn place_in_lanes(lanes: &mut Vec<Vec<usize>>, order: &[usize], pieces: &[Piece]) {
    let mut ends: Vec<i64> = Vec::new();
    for &i in order {
        if let Some(l) = ends.iter().position(|end| pieces[i].s >= *end) {
            lanes[l].push(i);
            ends[l] = pieces[i].d;
        } else {
            lanes.push(vec![i]);
            ends.push(pieces[i].d);
        }
    }
}

/// Draws each piece of a lane up to the start of the next, so a lane shows no gap.
fn stretch_to_next(lane: &[usize], pieces: &mut [Piece]) {
    for w in lane.windows(2) {
        if pieces[w[0]].d < pieces[w[1]].s {
            pieces[w[0]].d = pieces[w[1]].s;
        }
    }
}

/// Each item's lanes as stretches by state: `[item][lane]`.
type Lanes = Vec<Vec<Vec<Stretch>>>;

/// Every lane of every item resolved into stretches: the lane's own sessions claim it working,
/// and the shift's claims lay their states over it.
fn state_lanes(items: &[Item], pieces: &[Piece], claims: &[Claim]) -> Lanes {
    items
        .iter()
        .map(|it| {
            it.lanes
                .iter()
                .map(|lane| {
                    let start = lane.iter().map(|&i| pieces[i].s).min().unwrap_or(0);
                    let end = lane.iter().map(|&i| pieces[i].d).max().unwrap_or(0);
                    let mut all = claims.to_vec();
                    all.extend(lane.iter().map(|&i| Claim {
                        from: pieces[i].s,
                        to: pieces[i].d,
                        state: State::Working,
                        worker: String::new(),
                        reason: pieces[i].name.clone(),
                    }));
                    let worker = lane.first().map_or("", |&i| pieces[i].host.as_str());
                    time_states::lane(&all, worker, start, end)
                })
                .collect()
        })
        .collect()
}

/// How a stretch is filled: working in its model's colour, a usage limit hatched, an owner stop
/// or a pause left empty within the outline, an interruption dotted, blocked grey, no activity pale.
fn fill(state: State, model: &str, colours: &Colours) -> String {
    match state {
        State::Working => colours.of(model).to_owned(),
        State::UsageLimit => "url(#ns-hatch)".to_owned(),
        State::OwnerStop | State::Paused => "none".to_owned(),
        State::Interrupted => "url(#ns-dots)".to_owned(),
        State::Blocked => "#9ca3af".to_owned(),
        State::NoActivity => "#f3f4f6".to_owned(),
    }
}

const PATTERNS: &str = "<defs><pattern id=\"ns-hatch\" width=\"6\" height=\"6\" patternUnits=\"userSpaceOnUse\" patternTransform=\"rotate(45)\"><rect width=\"6\" height=\"6\" fill=\"#fff\"/><line x1=\"0\" y1=\"0\" x2=\"0\" y2=\"6\" stroke=\"#6b7280\" stroke-width=\"2\"/></pattern><pattern id=\"ns-dots\" width=\"5\" height=\"5\" patternUnits=\"userSpaceOnUse\"><rect width=\"5\" height=\"5\" fill=\"#fff\"/><circle cx=\"2.5\" cy=\"2.5\" r=\"1\" fill=\"#6b7280\"/></pattern></defs>\n";

/// Everything the drawing needs.
struct Chart<'a> {
    items: &'a [Item],
    pieces: &'a [Piece],
    /// The stretches by state, when the shift's records say where its time went.
    lanes: Option<&'a [Vec<Vec<Stretch>>]>,
    /// The shift's claims, for the legend's totals.
    claims: &'a [Claim],
    legend: &'a [(&'a String, &'a Model)],
    colours: &'a Colours,
    tzoff: i64,
    shift: &'a str,
    date: &'a str,
}

/// Where everything sits, in hundredths of a pixel.
struct Geometry {
    tmin: i64,
    tmax: i64,
    span: i64,
    label_right: i64,
    plot_left: i64,
    item_y: Vec<i64>,
    grid_top: i64,
    grid_bottom: i64,
    axis_y: i64,
    svg_w: i64,
    svg_h: i64,
    legend_x: i64,
    legend_h: i64,
}

const PLOT_W: i64 = 60_000;
const LANE_H: i64 = 1200;
const LEGEND_W: i64 = 35_000;
const LEGEND_Y: i64 = 1400;

fn n(v: usize) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

impl Chart<'_> {
    fn geometry(&self) -> Geometry {
        let tmin = self.pieces.iter().map(|p| p.s).min().unwrap_or(0);
        let tmax = self.pieces.iter().map(|p| p.d).max().unwrap_or(0);
        let label_w = self
            .items
            .iter()
            .filter(|it| !it.lanes.is_empty())
            .map(|it| n(it.shown().chars().count()) * 700)
            .fold(29_800, i64::max);
        let label_right = 2000 + label_w;
        let plot_left = label_right + 3200;
        let legend_h = 1600 + n(self.legend.len() + self.state_rows().len()) * 2200;
        let first_bar = (LEGEND_Y + legend_h).max(9600);
        let mut y = first_bar;
        let mut item_y = vec![0; self.items.len()];
        for (ix, it) in self
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| !it.lanes.is_empty())
        {
            item_y[ix] = y;
            y += n(it.lanes.len()) * LANE_H + 1200;
        }
        let axis_y = y + 1800;
        let svg_w = (plot_left + PLOT_W + 5200).max(102_000);
        Geometry {
            tmin,
            tmax,
            span: (tmax - tmin).max(1),
            label_right,
            plot_left,
            item_y,
            grid_top: first_bar - 800,
            grid_bottom: y,
            axis_y,
            svg_w,
            svg_h: axis_y + 3200,
            legend_x: svg_w - 2000 - LEGEND_W,
            legend_h,
        }
    }

    /// The legend's state rows: each state the drawing shows, its elapsed and its worker time.
    fn state_rows(&self) -> Vec<(State, i64, i64)> {
        if self.lanes.is_none() {
            return Vec::new();
        }
        let sessions: Vec<Session> = self
            .pieces
            .iter()
            .filter_map(|p| p.session.clone())
            .collect();
        let all = time_states::worker_lanes(self.claims, &sessions);
        let (wall, worker) = (time_states::elapsed(&all), time_states::accumulated(&all));
        State::ALL
            .iter()
            .filter_map(|s| {
                let (wall, worker) = (
                    wall.get(s).copied().unwrap_or(0),
                    worker.get(s).copied().unwrap_or(0),
                );
                let shows = worker >= MINUTE || (*s == State::Working && worker > 0);
                shows.then_some((*s, wall, worker))
            })
            .collect()
    }

    fn draw(&self) -> String {
        let g = self.geometry();
        let mut out = self.frame(&g);
        if self.lanes.is_some() {
            out.push_str(PATTERNS);
        }
        out.push_str(&self.bars(&g));
        out.push_str(&self.key(&g));
        out.push_str("</svg>\n");
        out
    }

    fn frame(&self, g: &Geometry) -> String {
        let title = match (self.shift.is_empty(), self.date.is_empty()) {
            (false, false) => format!("{} · {}", self.shift, self.date),
            (false, true) => self.shift.to_owned(),
            _ => self.date.to_owned(),
        };
        let mut out = String::new();
        put!(out, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" font-family=\"-apple-system,Segoe UI,Helvetica,Arial,sans-serif\" font-size=\"12\">\n", px(g.svg_w), px(g.svg_h));
        out.push_str("<rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n");
        put!(
            out,
            "<text x=\"20.00\" y=\"30.00\" font-size=\"16\" font-weight=\"600\">{}</text>\n",
            crate::xml_text::escape(&title)
        );
        out.push_str("<text x=\"20.00\" y=\"52.00\" fill=\"#666\">Work done one after another sits on one line; work done at the same time stacks.</text>\n");
        let step = step_of(g.span);
        let mut tick = (g.tmin + self.tzoff + step - 1).div_euclid(step) * step;
        let last = (g.tmax + self.tzoff).div_euclid(step) * step;
        while tick <= last {
            let epoch = tick - self.tzoff;
            if epoch >= g.tmin && epoch <= g.tmax {
                let gx = px(xat(g, epoch));
                put!(out, "<line x1=\"{gx}\" y1=\"{}\" x2=\"{gx}\" y2=\"{}\" stroke=\"#e5e5e5\"/><text x=\"{gx}\" y=\"{}\" text-anchor=\"middle\" fill=\"#777\">{}</text>\n", px(g.grid_top), px(g.grid_bottom), px(g.axis_y), hhmm(epoch, self.tzoff));
            }
            tick += step;
        }
        out
    }

    fn bars(&self, g: &Geometry) -> String {
        let mut out = String::new();
        for (ix, it) in self
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| !it.lanes.is_empty())
        {
            let nl = n(it.lanes.len());
            let row = g.item_y[ix];
            put!(
                out,
                "<text x=\"{}\" y=\"{}\" text-anchor=\"end\" fill=\"#222\">{}</text>\n",
                px(g.label_right),
                px(row + nl * 600 + 400),
                crate::xml_text::escape(&it.shown())
            );
            let mut extent = (i64::MAX, i64::MIN);
            match self.lanes {
                Some(lanes) => self.state_bars(&mut out, g, it, &lanes[ix], row, &mut extent),
                None => self.piece_bars(&mut out, g, it, row, &mut extent),
            }
            let (minx, maxx) = extent;
            put!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"1\" fill=\"none\" stroke=\"#9ca3af\" stroke-width=\"0.6\"/>\n", px(minx), px(row), px(maxx - minx), px(nl * LANE_H));
        }
        out
    }

    /// An item's lanes drawn as stretches by state, widening `extent` to the bars drawn.
    fn state_bars(
        &self,
        out: &mut String,
        g: &Geometry,
        it: &Item,
        lanes: &[Vec<Stretch>],
        row: i64,
        extent: &mut (i64, i64),
    ) {
        for (l, stretches) in lanes.iter().enumerate() {
            for st in stretches {
                let x = xat(g, st.from);
                let w = (xat(g, st.to) - x).max(0);
                widen(extent, x, w);
                let model = if st.state == State::Working {
                    st.reason.as_str()
                } else {
                    ""
                };
                let tip = format!(
                    "{} · {} · {}–{} · {}",
                    it.shown(),
                    st.state.label(),
                    hhmm(st.from, self.tzoff),
                    hhmm(st.to, self.tzoff),
                    st.reason
                );
                put!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"><title>{}</title></rect>\n", px(x), px(row + n(l) * LANE_H), px(w), px(LANE_H), fill(st.state, model, self.colours), crate::xml_text::escape(&tip));
            }
        }
    }

    /// An item's lanes drawn as its sessions, coloured by model, widening `extent` to the bars
    /// drawn.
    fn piece_bars(
        &self,
        out: &mut String,
        g: &Geometry,
        it: &Item,
        row: i64,
        extent: &mut (i64, i64),
    ) {
        for (l, lane) in it.lanes.iter().enumerate() {
            for &i in lane {
                let p = &self.pieces[i];
                let x = xat(g, p.s);
                let w = (xat(g, p.d) - x).max(0);
                widen(extent, x, w);
                let tip = self.piece_tip(it, p);
                put!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"><title>{}</title></rect>\n", px(x), px(row + n(l) * LANE_H), px(w), px(LANE_H), self.colours.of(&p.name), crate::xml_text::escape(&tip));
            }
        }
    }

    /// A session bar's tooltip: the item, the model, the clock span and the tokens.
    fn piece_tip(&self, it: &Item, p: &Piece) -> String {
        let mut tip = format!(
            "{} · {} · {}–{}",
            it.shown(),
            p.name,
            hhmm(p.s, self.tzoff),
            hhmm(p.e.max(p.s), self.tzoff)
        );
        if let Some(t) = p.tin {
            put!(tip, " · {} in", scale(t));
        }
        if let Some(t) = p.tout {
            put!(tip, " · {} out", scale(t));
        }
        tip
    }

    fn key(&self, g: &Geometry) -> String {
        let mut out = String::new();
        put!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"6\" fill=\"#fafafa\" stroke=\"#ddd\"/>\n", px(g.legend_x), px(LEGEND_Y), px(LEGEND_W), px(g.legend_h));
        for (i, (name, m)) in self.legend.iter().enumerate() {
            let sy = LEGEND_Y + 1000 + n(i) * 2200;
            let mut totals = legtime(m.work);
            if m.tin_ok {
                put!(totals, " · {} in", scale(m.tin));
            }
            if m.tout_ok {
                put!(totals, " · {} out", scale(m.tout));
            }
            put!(out, "<rect x=\"{}\" y=\"{}\" width=\"12.00\" height=\"12.00\" rx=\"2\" fill=\"{}\"/><text x=\"{}\" y=\"{}\" font-weight=\"600\">{}</text><text x=\"{}\" y=\"{}\" text-anchor=\"end\" fill=\"#444\">{}</text>\n",
                px(g.legend_x + 1200), px(sy), self.colours.of(name), px(g.legend_x + 3000), px(sy + 1000), crate::xml_text::escape(name), px(g.legend_x + LEGEND_W - 1000), px(sy + 1000), crate::xml_text::escape(&totals));
        }
        for (i, (state, wall, worker)) in self.state_rows().into_iter().enumerate() {
            let sy = LEGEND_Y + 1000 + n(self.legend.len() + i) * 2200;
            // The bars of work are drawn in the models' colours, which the rows above name.
            if state != State::Working {
                put!(out, "<rect x=\"{}\" y=\"{}\" width=\"12.00\" height=\"12.00\" rx=\"2\" fill=\"{}\" stroke=\"#9ca3af\" stroke-width=\"0.6\"/>", px(g.legend_x + 1200), px(sy), fill(state, "", self.colours));
            }
            let totals = state_totals(wall, worker);
            put!(out, "<text x=\"{}\" y=\"{}\">{}</text><text x=\"{}\" y=\"{}\" text-anchor=\"end\" fill=\"#444\">{}</text>\n",
                px(g.legend_x + 3000), px(sy + 1000), crate::xml_text::escape(state.label()), px(g.legend_x + LEGEND_W - 1000), px(sy + 1000), crate::xml_text::escape(&totals));
        }
        out
    }
}

/// Where a moment sits on the plot.
/// Widens `(min, max)` to take in a bar at `x`, `w` wide.
fn widen(extent: &mut (i64, i64), x: i64, w: i64) {
    extent.0 = extent.0.min(x);
    extent.1 = extent.1.max(x + w);
}

fn xat(g: &Geometry, t: i64) -> i64 {
    g.plot_left + (t - g.tmin) * PLOT_W / g.span
}
