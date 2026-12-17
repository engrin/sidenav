//! Snapping and the route search.
//!
//! The search runs on directed edges (edge-based A*). That makes the direction you arrive in part of the state,
//! which is what the destination side needs: a destination point lies left or right of its street, and only the
//! directed edge(s) that have it on the requested side are accepted as final states.

use crate::corrections::{self, Correction, Resolved};
use crate::format::{class, lane, Control, Graph};
use crate::geo::{bearing, dist, polyline_len, project, turn_angle, P};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Any,
    Left,
    Right,
}

impl std::str::FromStr for Side {
    type Err = String;
    fn from_str(s: &str) -> Result<Side, String> {
        match s {
            "any" => Ok(Side::Any),
            "left" | "links" | "l" => Ok(Side::Left),
            "right" | "rechts" | "r" => Ok(Side::Right),
            _ => Err(format!("side must be right, left or any, not {s:?}")),
        }
    }
}

/// What the search minimises.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Optimize {
    /// Travel time: road speeds plus turns and waiting at junctions.
    Time,
    /// Distance driven. Turn rules, the destination side and the turnaround rules still apply.
    Distance,
}

impl std::str::FromStr for Optimize {
    type Err = String;
    fn from_str(s: &str) -> Result<Optimize, String> {
        match s {
            "time" | "fastest" => Ok(Optimize::Time),
            "distance" | "shortest" => Ok(Optimize::Distance),
            _ => Err(format!("optimize must be time or distance, not {s:?}")),
        }
    }
}

/// Distance mode counts every metre as if driven at this speed (m/s, 50 km/h), so costs stay in seconds and the A*
/// heuristic (straight line at `VMAX`) stays a lower bound.
const DIST_SPEED: f64 = 50.0 / 3.6;

#[derive(Clone, Debug)]
pub struct Options {
    /// Fastest or shortest route.
    pub optimize: Optimize,
    /// Which side the destination should be on when you arrive.
    pub side: Side,
    /// Direction the vehicle is facing at the start (compass degrees), if known.
    pub start_heading: Option<f64>,
    /// Which side of the street the vehicle is parked on at the start: it faces the direction that has the start
    /// point on that side. `Any` when unknown.
    pub start_side: Side,
    /// Seconds added to a U-turn on an ordinary road.
    pub uturn_penalty: f64,
    /// Street the destination address is on (from search), so the route ends on that street.
    pub target_street: Option<String>,
    /// Seconds lost at a stop sign when turning right or going straight on.
    pub stop_s: f64,
    /// Seconds lost at a stop sign when turning left (a gap in both directions is needed).
    pub stop_left_s: f64,
    /// Seconds lost at a give-way sign, entering a roundabout, or joining a road that has priority.
    pub give_way_s: f64,
    /// Seconds lost at traffic lights, on average over the light cycle.
    pub signals_s: f64,
    /// The user's own corrections to the map (see [`crate::corrections`]).
    pub corrections: Vec<Correction>,
    /// Live traffic, as corrections (`avoid` for closures, `delay` for jams); applied like [`Options::corrections`]
    /// but matched to motorways and trunk roads only ([`corrections::resolve_traffic`]), its delays reported
    /// separately as [`Path::traffic_s`].
    pub traffic: Vec<Correction>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            optimize: Optimize::Time,
            side: Side::Any,
            start_heading: None,
            start_side: Side::Any,
            uturn_penalty: 120.0,
            target_street: None,
            stop_s: 6.0,
            stop_left_s: 8.0,
            give_way_s: 3.0,
            signals_s: 12.0,
            corrections: Vec::new(),
            traffic: Vec::new(),
        }
    }
}

/// A point snapped onto an edge.
#[derive(Clone, Debug)]
pub struct Snap {
    pub edge: u32,
    /// Segment index within the edge polyline (from -> to order).
    pub seg: usize,
    /// Fraction of the edge length from its `from` node to the snapped point.
    pub frac: f64,
    /// Distance from the input point to the road, metres.
    pub dist: f64,
    pub point: P,
    /// > 0: the input point lies left of the edge's from -> to direction, < 0: right.
    pub cross: f64,
    pub input: P,
    /// The snapped point lies at the edge's first or last node (within `AT_END_M`): the input point is beside or
    /// beyond that end, and `cross`, measured against the edge's line, tells nothing for a car leaving that node.
    pub at_end: bool,
}

impl Snap {
    /// Which side the input point is on when driving the edge in direction `dir` (0 = from -> to).
    /// `None` when the point is (nearly) on the centreline and no side can be told.
    pub fn side_when_driving(&self, dir: u32) -> Option<Side> {
        if self.dist < 1.5 {
            return None;
        }
        let left_of_fwd = self.cross > 0.0;
        Some(if left_of_fwd == (dir == 0) { Side::Left } else { Side::Right })
    }
}

/// A snapped point this close to an edge's end node, metres, lies at that node (`Snap::at_end`).
const AT_END_M: f64 = 0.5;

/// The closest point to `p` on edge `e` with the polyline `pts`.
fn snap_to(e: u32, pts: &[P], p: P) -> Snap {
    let total = polyline_len(pts).max(1e-9);
    let mut along = 0.0;
    let mut s: Option<Snap> = None;
    for (i, w) in pts.windows(2).enumerate() {
        let seg_len = dist(w[0], w[1]);
        let pr = project(p, w[0], w[1]);
        if s.as_ref().map_or(true, |b| pr.dist < b.dist) {
            let at = along + pr.t * seg_len;
            s = Some(Snap {
                edge: e,
                seg: i,
                frac: (at / total).clamp(0.0, 1.0),
                dist: pr.dist,
                point: pr.point,
                cross: pr.cross,
                input: p,
                at_end: at <= AT_END_M || total - at <= AT_END_M,
            });
        }
        along += seg_len;
    }
    s.expect("an edge has at least two points")
}

/// All edges within `radius_m` of `p`, the closest point on each, nearest first.
pub fn snap(g: &Graph, p: P, radius_m: f64) -> Vec<Snap> {
    let gs = g.grid;
    let la = (p.lat * 1e7) as i64;
    let lo = (p.lon * 1e7) as i64;
    let r_lat = (radius_m / 111_000.0 * 1e7) as i64;
    let r_lon = (radius_m / (111_000.0 * p.lat.to_radians().cos()) * 1e7) as i64;
    let cy0 = ((la - r_lat - gs.min_lat as i64) / gs.cell as i64).max(0);
    let cy1 = (la + r_lat - gs.min_lat as i64) / gs.cell as i64;
    let cx0 = ((lo - r_lon - gs.min_lon as i64) / gs.cell as i64).max(0);
    let cx1 = (lo + r_lon - gs.min_lon as i64) / gs.cell as i64;
    let mut best: HashMap<u32, Snap> = HashMap::new();
    for cy in cy0..=cy1.max(cy0) {
        for cx in cx0..=cx1.max(cx0) {
            for &e in g.cell_edges(cx as u32, cy as u32) {
                if best.contains_key(&e) {
                    continue;
                }
                let s = snap_to(e, &g.edge_points(e), p);
                if s.dist <= radius_m {
                    best.insert(e, s);
                }
            }
        }
    }
    let mut v: Vec<Snap> = best.into_values().collect();
    // ties (a point on a junction is equally near all its edges) by edge id: HashMap order differs per process
    v.sort_by(|a, b| a.dist.total_cmp(&b.dist).then(a.edge.cmp(&b.edge)));
    v
}

#[derive(Debug)]
pub struct Path {
    /// Directed edges driven, in order. The first is entered at `start`, the last left at `end`.
    pub dedges: Vec<u32>,
    pub start: Snap,
    pub end: Snap,
    /// Search cost in seconds, including turn penalties.
    pub cost_s: f64,
    /// Seconds spent in turns and at stop signs, give-way signs and lights (part of the travel time, unlike the
    /// U-turn penalty, which only steers the search).
    pub delay_s: f64,
    /// The part of `delay_s` that comes from live traffic ([`Options::traffic`]).
    pub traffic_s: f64,
    /// The side the destination is actually on when arriving.
    pub arrive_side: Option<Side>,
    /// False when the requested side could not be reached (e.g. one-way street) and any side was used instead.
    pub side_satisfied: bool,
    /// Whether the given target street was found near the destination (`None`: no street given). When it was not,
    /// the route ends on the nearest street instead.
    pub target_street_found: Option<bool>,
    /// The route starts against the given heading or start side: the driver has to turn around first.
    pub start_turnaround: bool,
}

#[derive(Debug)]
pub enum RouteError {
    NoRoadNearStart,
    NoRoadNearTarget,
    NoRoute,
}

impl std::fmt::Display for RouteError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            RouteError::NoRoadNearStart => "no drivable road near the start",
            RouteError::NoRoadNearTarget => "no drivable road near the destination",
            RouteError::NoRoute => "no route found",
        })
    }
}
impl std::error::Error for RouteError {}

/// Max speed used by the A* heuristic, m/s. Must not be below any edge speed.
const VMAX: f64 = 250.0 / 3.6;
const START: u32 = u32::MAX;

struct Target {
    dedge: u32,
    snap: usize,
    /// seconds from the tail of `dedge` to the destination, plus snapping preference
    cost: f64,
    /// `dedge` leaves the node the destination lies beyond (`Snap::at_end`): no final state when reached by turning
    /// round at that node, only when turning in from another road
    no_uturn: bool,
}

/// Real seconds a U-turn takes; the search may charge more (`Options::uturn_penalty`) to avoid them.
const UTURN_S: f64 = 20.0;

/// Whether a driver going from `a` into `b` must give way without a sign: entering a roundabout, or joining a
/// more important road (residential street onto a main road). Lower class numbers are more important.
fn must_yield(g: &Graph, a: u32, b: u32, ang: f64) -> bool {
    let (ia, ib) = (g.info(a >> 1), g.info(b >> 1));
    if ia.roundabout {
        return false;
    }
    if ib.roundabout {
        return true;
    }
    // only at a real junction, not where a road just changes its class
    if g.out(g.d_head(a)).iter().filter(|&&x| x != a ^ 1).count() < 2 {
        return false;
    }
    // slip roads merge onto motorways and trunk roads through an acceleration lane
    if ia.link && ib.class <= class::TRUNK {
        return false;
    }
    if ang.abs() < 35.0 && g.edge_name(a >> 1) == g.edge_name(b >> 1) && !g.edge_name(a >> 1).is_empty() {
        return false;
    }
    ib.class <= class::TERTIARY && ia.class > ib.class
}

/// Whether a U-turn on a road of class `c` is allowed. None on motorways and trunk roads, nor in car park entrances,
/// driveways and other service roads: turning around belongs on public streets. None in the middle of a main road
/// either (several lanes, solid centre lines, heavy traffic), only at its dead end.
fn uturn_allowed(c: u8, dead_end: bool) -> bool {
    !(c <= class::TRUNK || c == class::SERVICE || (!dead_end && c <= class::PRIMARY))
}

/// Longest way between two one-way carriageways that still counts as a gap in the median, metres. Oberbayern
/// (2026-12-14): of the left-left turnarounds through one link between the two carriageways of one main road
/// (secondary to primary, ~1500), half go through a link of up to 13 m, 90 % up to 31 m; longer links are mostly
/// separate streets of a wide junction. The same as `guide::MERGE_STEPS_M`, so every turnaround that the
/// instructions join into one "Wenden" falls under the U-turn rules.
pub const CROSSOVER_M: f64 = 35.0;

/// A drive through a possible gap between carriageways: it left the one-way edge `from`, has since driven `len`
/// metres on short pieces (a median crossover, often split by the crossing street, or the pieces of a junction)
/// and turned by `turned` degrees (negative = left), never to the right.
#[derive(Clone, Copy, Debug)]
pub struct Gap {
    from: u32,
    len: f64,
    turned: f64,
}

/// One step of following a gap: driving from `d` (inside the gap `on_d`, if any) into `b`. Returns whether `b` is
/// the far carriageway of a turnaround through the gap (one-way, reached by turning left by 150°–210° in total within
/// `CROSSOVER_M`, never to the right), and the gap `b` is in. Roundabouts are never part of one.
pub fn gap_step(g: &Graph, on_d: Option<Gap>, d: u32, b: u32) -> (bool, Option<Gap>) {
    let oneway = |x: u32| g.d_speed_kmh(x ^ 1) == 0;
    let len = g.edge_len_m(b >> 1);
    let starts = oneway(d) && len <= CROSSOVER_M;
    if (on_d.is_none() && !starts) || g.info(d >> 1).roundabout || g.info(b >> 1).roundabout {
        return (false, None);
    }
    let t = turn_angle(g.d_end_bearing(d), g.d_start_bearing(b));
    if t >= 15.0 {
        return (false, None);
    }
    if let Some(p) = on_d {
        let turned = p.turned + t;
        if oneway(b) && b >> 1 != p.from >> 1 && (-210.0..=-150.0).contains(&turned) {
            return (true, None);
        }
        if p.len + len <= CROSSOVER_M && turned > -210.0 {
            return (false, Some(Gap { from: p.from, len: p.len + len, turned }));
        }
    }
    (false, starts.then_some(Gap { from: d, len, turned: t }))
}

/// Turnarounds through a gap between carriageways along a path of directed edges: (index of the carriageway left,
/// index of the one joined), as the search sees them.
pub fn gap_uturns(g: &Graph, dedges: &[u32]) -> Vec<(usize, usize)> {
    let (mut v, mut on, mut since) = (Vec::new(), None::<Gap>, 0);
    for i in 0..dedges.len().saturating_sub(1) {
        let (uturn, next) = gap_step(g, on, dedges[i], dedges[i + 1]);
        if uturn {
            v.push((since, i + 1));
        }
        if next.is_some_and(|x| x.from == dedges[i]) {
            since = i; // a new gap begins after edge i
        }
        on = next;
    }
    v
}

/// Search cost added for a turnaround through a gap from carriageway `a` to `b`: the U-turn rules and penalty of the
/// more important of the two roads; `None` where a U-turn is not allowed (main roads: their crossovers are for
/// turning into the street opposite). The turns themselves are charged as usual (about the real time it takes).
fn gap_uturn_cost(g: &Graph, a: u32, b: u32, opts: &Options) -> Option<f64> {
    let c = g.info(a >> 1).class.min(g.info(b >> 1).class);
    uturn_allowed(c, false).then_some(opts.uturn_penalty)
}

/// Marks a search state "inside a gap" (see [`Gap`]): the same directed edge is a separate state then, so the
/// turnaround rule, which depends on how the edge was entered, never hides the way across the gap from the street
/// opposite. Directed edge ids stay below this bit.
const IN_GAP: u32 = 1 << 31;

/// State bit: a `Target::no_uturn` edge entered by turning round at its tail, so no final state. Kept apart from
/// the same edge entered from another road, which may still end there. Directed edge ids stay below this bit.
const TURNED: u32 = 1 << 30;

/// Search cost of a turn against the lane arrows (see [`against_arrows`]): a penalty rather than a ban, so a wrongly
/// tagged lane makes a route longer, never impossible.
const AGAINST_ARROWS_S: f64 = 60.0;

/// Whether turning from `a` into `b` (by `ang` degrees, positive = right) goes against the lane arrows at the end
/// of `a`: every car lane there carries arrows (`turn:lanes`) and none fits the turn. Only at a junction (another
/// way to take), not into a driveway, car park or forecourt, which the arrows do not cover, and not where the
/// arrows are for a junction further on. Lenient, so only a clear contradiction counts: a left arrow fits any turn
/// less than 10° to the right, a through arrow up to 60° either way, a lane merging into another fits everything.
fn against_arrows(g: &Graph, a: u32, b: u32, ang: f64) -> bool {
    use lane::*;
    let Some((masks, true)) = g.lanes(a) else { return false };
    let cars: Vec<u32> = masks.iter().copied().filter(|m| m & NO_CAR == 0).collect();
    if cars.is_empty() || cars.contains(&0) {
        return false; // a lane without arrows may go anywhere
    }
    let free = |x: u32| {
        let i = g.info(x >> 1);
        !i.driveway && !i.destination
    };
    if !free(b) || !g.out(g.d_head(a)).iter().any(|&o| o != b && o != a ^ 1 && free(o)) {
        return false;
    }
    let all = cars.iter().fold(0, |x, m| x | m);
    // The `.snr` does not know where a way ends. When the same lanes go on along the same street, the arrows are
    // for a junction further on, unless none of them goes straight on (Oberbayern: 87 of the 88 junctions in the
    // middle of a way with arrows are told by this; the outer branch at Gabelsbergerstraße, right|right, is kept).
    let goes_on = g.out(g.d_head(a)).iter().any(|&o| {
        o != b && o != a ^ 1 && g.edge_name(o >> 1) == g.edge_name(a >> 1) && g.lanes(o).map(|l| l.0) == Some(masks)
    });
    if goes_on && all & THROUGH != 0 {
        return false;
    }
    let fits = |bits: u32, ok: bool| all & bits != 0 && ok;
    !(fits(THROUGH, ang.abs() < 60.0)
        || fits(LEFT | SLIGHT_LEFT | SHARP_LEFT, ang < 10.0)
        || fits(RIGHT | SLIGHT_RIGHT | SHARP_RIGHT, ang > -10.0)
        || fits(REVERSE, ang.abs() > 120.0)
        || fits(MERGE_TO_LEFT | MERGE_TO_RIGHT, true))
}

/// The turn from `a` into `b` at their shared node: (search cost, real seconds), or `None` if not allowed.
fn turn_cost(g: &Graph, a: u32, b: u32, opts: &Options, fix: &Resolved) -> Option<(f64, f64)> {
    if !g.turn_allowed(a, b) || fix.avoid.contains(&b) {
        return None;
    }
    let extra = fix.delay_s.get(&a).copied().unwrap_or(0.0);
    if a ^ 1 == b {
        // turning at the end of a dead end is normal, in the middle of a street it is not
        let dead_end = g.out(g.d_head(a)).len() <= 1;
        if !uturn_allowed(g.info(a >> 1).class, dead_end) {
            return None;
        }
        let cost = if dead_end { 15.0 } else { opts.uturn_penalty };
        return Some((cost + extra, cost.min(UTURN_S) + extra));
    }
    let ang = turn_angle(g.d_end_bearing(a), g.d_start_bearing(b));
    let abs = ang.abs();
    let turn = if abs < 35.0 {
        0.0
    } else if ang > 0.0 {
        // right turn: no oncoming traffic to cross (right-hand traffic)
        if abs > 120.0 { 8.0 } else { 4.0 }
    } else if abs > 120.0 {
        14.0
    } else {
        9.0
    };
    // the user's correction wins over the map; with neither, the road classes decide who gives way
    let control = match fix.control.get(&a) {
        Some(c) => *c,
        None => g.control(a).or_else(|| must_yield(g, a, b, ang).then_some(Control::GiveWay)),
    };
    let wait = match control {
        Some(Control::Stop) if ang <= -35.0 => opts.stop_left_s,
        Some(Control::Stop) => opts.stop_s,
        Some(Control::GiveWay) => opts.give_way_s,
        Some(Control::Signals) => opts.signals_s,
        None => 0.0,
    };
    let t = turn + wait + extra;
    let arrows = if against_arrows(g, a, b, ang) { AGAINST_ARROWS_S } else { 0.0 };
    Some((t + arrows, t))
}

/// Search cost of driving on a track, relative to its travel time.
const TRACK_FACTOR: f64 = 3.0;

/// How far from the destination point roads are considered, metres.
const TARGET_RADIUS_M: f64 = 300.0;

/// A street name reduced for comparison: "Plinganserstr." and "Plinganserstraße" are the same street.
pub fn street_key(name: &str) -> String {
    let s = name.to_lowercase().replace('ß', "ss");
    let s = s.replace("strasse", "str").replace("str.", "str");
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Whether a route that has driven `d` (a service road, driveway or track) may now join a public road: not when the
/// service roads since the last public road include a driveway, track or customers-only service road (car park,
/// petrol station forecourt, drive-through: `EdgeInfo::destination`), unless they lead back to the start. So these
/// are only the first or last piece of a route, never a shortcut nor a loop to turn around, but the service roads
/// behind them (a farm road reached over a track) can be the destination.
fn may_leave_service(g: &Graph, parent: &HashMap<u32, u32>, d: u32) -> bool {
    let mut cur = d;
    let mut seen = false;
    for _ in 0..64 {
        let i = g.info((cur & !(IN_GAP | TURNED)) >> 1);
        if i.class != class::SERVICE {
            return !seen;
        }
        seen |= i.driveway || i.destination;
        match parent.get(&cur) {
            Some(&p) if p | 1 == START => return true,
            Some(&p) => cur = p,
            None => return !seen,
        }
    }
    !seen
}

/// Edges a backward check may visit before it gives up and lets the search decide.
const REACH_LIMIT: usize = 2_000;

/// False when none of the directed edges `goal` can be reached from the start edge, proven by a backward search over
/// allowed turns that closes before `REACH_LIMIT` edges. A failing fallback level would otherwise make the A* search
/// everything reachable (about a second for Oberbayern); a target that needs a banned turnaround (the way out of a
/// dead-end service road) is cut off after a handful of edges. The rules that depend on the route so far (driveways
/// and tracks only at the ends) are left out, which only adds edges, so a "false" is always right.
fn may_reach(g: &Graph, goal: &[u32], start_edge: u32, opts: &Options, fix: &Resolved) -> bool {
    let mut seen: std::collections::HashSet<u32> = goal.iter().copied().collect();
    let mut todo: Vec<u32> = seen.iter().copied().collect();
    while let Some(b) = todo.pop() {
        if b >> 1 == start_edge {
            return true;
        }
        for &a in g.into(g.d_tail(b)) {
            if !seen.contains(&a) && turn_cost(g, a, b, opts, fix).is_some() {
                if seen.len() >= REACH_LIMIT {
                    return true;
                }
                seen.insert(a);
                todo.push(a);
            }
        }
    }
    false
}

pub fn route(g: &Graph, from: P, to: P, opts: &Options) -> Result<Path, RouteError> {
    let mut fix = corrections::resolve(g, &opts.corrections);
    let traffic = corrections::resolve_traffic(g, &opts.traffic);
    fix.avoid.extend(&traffic.avoid);
    for (&d, &s) in &traffic.delay_s {
        *fix.delay_s.entry(d).or_default() += s;
    }
    // search cost of driving directed edge `d`, and of a turn (in distance mode only U-turns keep their penalty)
    // tracks count three times their travel time: the last resort to a farm, never a way round to the side of a
    // public street. In distance mode too, so a track weighs as much against a road at `DIST_SPEED` as it does in
    // time mode (counted by length it would weigh five times less).
    let cost_of = |d: u32| {
        if g.info(d >> 1).track {
            return g.d_time(d) * TRACK_FACTOR;
        }
        match opts.optimize {
            Optimize::Time => g.d_time(d),
            Optimize::Distance => g.edge_len_m(d >> 1) / DIST_SPEED,
        }
    };
    // (in distance mode a turn against the lane arrows keeps its penalty too: the search cost beyond the real time)
    let turn_w = |(tc, real): (f64, f64), a: u32, b: u32| if opts.optimize == Optimize::Distance && b != a ^ 1 { tc - real } else { tc };
    let start = snap(g, from, 250.0).into_iter().next().ok_or(RouteError::NoRoadNearStart)?;
    let tsnaps = snap(g, to, TARGET_RADIUS_M);
    if tsnaps.is_empty() {
        return Err(RouteError::NoRoadNearTarget);
    }
    // The destination's own street: given by the caller (the address from search), searched for anywhere within
    // the snapping radius, so a building set back from its street still ends on that street, not on a closer
    // driveway behind it. Without one, the nearest street.
    let wanted = opts.target_street.as_deref().map(street_key).filter(|k| !k.is_empty());
    let on_wanted = |s: &Snap| wanted.as_ref().is_some_and(|k| street_key(g.edge_name(s.edge)) == *k);
    let target_street_found = wanted.as_ref().map(|_| tsnaps.iter().any(|s| on_wanted(s)));
    // Without the target street, nobody lives on a motorway, a trunk road or a ramp: end on the nearest other road.
    // A primary road is skipped too when a street was given but not found (a hamlet address, `addr:place`: the farm
    // lies on the small road, not on the B road passing it). Only when nothing else is near, any road is used.
    let through = |s: &Snap| {
        let i = g.info(s.edge);
        i.link || i.class <= class::TRUNK || (i.class == class::PRIMARY && target_street_found == Some(false))
    };
    let tsnaps: Vec<Snap> = if target_street_found == Some(true) || tsnaps.iter().all(|s| through(s)) {
        tsnaps
    } else {
        tsnaps.into_iter().filter(|s| !through(s)).collect()
    };
    // A track is the own street only when no road is within 30 m more (allotment paths are often tracks too).
    let mut tsnaps = tsnaps;
    if let Some(road) = tsnaps.iter().find(|s| !g.info(s.edge).track) {
        if road.dist <= tsnaps[0].dist + 30.0 {
            tsnaps.sort_by_key(|s| g.info(s.edge).track); // stable: still nearest first within roads and tracks
        }
    }
    let nearest = tsnaps[0].dist;
    // Candidates: the own street, plus streets up to 20 m further than the nearest one: the other carriageway of a
    // dual carriageway, or the next street when the requested side cannot be reached on the own street.
    let tsnaps: Vec<Snap> = {
        let (own, near): (Vec<Snap>, Vec<Snap>) = tsnaps.into_iter().partition(|s| on_wanted(s));
        own.into_iter().take(8).chain(near.into_iter().filter(|s| s.dist <= nearest + 20.0).take(8)).collect()
    };
    let street: String = match target_street_found {
        Some(true) => wanted.clone().unwrap(),
        _ => street_key(g.edge_name(tsnaps[0].edge)),
    };
    // An unnamed own street (farm roads in hamlets) is the nearest edge plus the unnamed edges joining it.
    let touches = |a: u32, b: u32| {
        let (af, at) = (g.edge_from(a), g.edge_to(a));
        [g.edge_from(b), g.edge_to(b)].iter().any(|&n| n == af || n == at)
    };
    let own_street = |i: usize| {
        let e = tsnaps[i].edge;
        if street.is_empty() {
            i == 0 || (g.edge_name(e).is_empty() && touches(e, tsnaps[0].edge))
        } else {
            street_key(g.edge_name(e)) == street
        }
    };

    // The node a snapped point lies at (see `Snap::at_end`), and whether the destination lies beyond the end of a
    // dead end there: no side can be told then.
    let end_node = |s: &Snap| s.at_end.then(|| if s.frac < 0.5 { g.edge_from(s.edge) } else { g.edge_to(s.edge) });
    let beyond_dead_end = |s: &Snap| end_node(s).is_some_and(|n| g.out(n).len() <= 1);

    let targets = |want: Side, own_only: bool| -> Vec<Target> {
        let mut v = Vec::new();
        for (i, s) in tsnaps.iter().enumerate() {
            if own_only && !own_street(i) {
                continue;
            }
            for dir in 0..2u32 {
                let d = s.edge * 2 + dir;
                if g.d_speed_kmh(d) == 0 {
                    continue;
                }
                // beyond the node the edge leaves, the point lies behind the car: not reached by turning round there
                let no_uturn = want != Side::Any && end_node(s) == Some(g.d_tail(d));
                // on a farm track the car is already at the farm: no side demand there (else it may drive the whole
                // track round to arrive from its far end)
                let ok = want == Side::Any
                    || g.info(s.edge).track
                    || beyond_dead_end(s)
                    || s.side_when_driving(dir).map_or(true, |side| side == want);
                if !ok {
                    continue;
                }
                let along = if dir == 0 { s.frac } else { 1.0 - s.frac };
                // walking a little further from the road costs about 2 s per metre
                v.push(Target { dedge: d, snap: i, cost: along * cost_of(d) + (s.dist - nearest) * 2.0, no_uturn });
            }
        }
        v
    };
    // Whether driving the start edge in direction `dir` means turning around first: against the heading, or
    // parked on the side that faces the other way.
    let facing_away = |dir: u32| {
        let against_heading = opts.start_heading.is_some_and(|hd| {
            let pts = g.edge_points(start.edge);
            let b = bearing(pts[start.seg], pts[start.seg + 1]) + if dir == 1 { 180.0 } else { 0.0 };
            turn_angle(hd, b % 360.0).abs() > 100.0
        });
        let wrong_side = opts.start_side != Side::Any && start.side_when_driving(dir).is_some_and(|s| s != opts.start_side);
        against_heading || wrong_side
    };
    // One search towards a set of final states; None when none of them can be reached.
    let search = |tg: &[Target]| -> Option<((i64, usize, u32, bool), HashMap<u32, u32>)> {
        let mut target_of: HashMap<u32, Vec<usize>> = HashMap::new();
        for (i, t) in tg.iter().enumerate() {
            target_of.entry(t.dedge).or_default().push(i);
        }
        // the state for entering `b` from `a`: a U-turn into a `no_uturn` target is kept apart (`TURNED`)
        let turned = |a: u32, b: u32| {
            let no_uturn = target_of.get(&b).is_some_and(|ts| ts.iter().any(|&i| tg[i].no_uturn));
            if b == a ^ 1 && no_uturn { TURNED } else { 0 }
        };

        let ms = |s: f64| (s * 1000.0).round() as i64;
        let h = |node: u32| ms(dist(g.node(node), to) / VMAX);

        // best finish so far: (cost ms, target index, last directed edge, drove only along the start edge)
        let mut best: Option<(i64, usize, u32, bool)> = None;
        let mut heap: BinaryHeap<Reverse<(i64, i64, u32)>> = BinaryHeap::new(); // (f, g, dedge)
        let mut gbest: HashMap<u32, i64> = HashMap::new();
        let mut parent: HashMap<u32, u32> = HashMap::new();
        let mut gaps: HashMap<u32, Gap> = HashMap::new(); // states inside a gap: where it began

        // ---- start: both directions of the start edge, if allowed
        for dir in 0..2u32 {
            let d = start.edge * 2 + dir;
            if g.d_speed_kmh(d) == 0 {
                continue;
            }
            let time = cost_of(d);
            let along_left = if dir == 0 { 1.0 - start.frac } else { start.frac };
            let heading_pen = if facing_away(dir) { 60.0 } else { 0.0 };
            // destination further along the same directed edge
            for &ti in target_of.get(&d).map(|v| v.as_slice()).unwrap_or(&[]) {
                let t = &tg[ti];
                let tf = tsnaps[t.snap].frac;
                let ahead = if dir == 0 { tf >= start.frac } else { tf <= start.frac };
                if ahead {
                    let along_target = if dir == 0 { tf } else { 1.0 - tf };
                    let pref = t.cost - along_target * time;
                    let c = ms(heading_pen + (tf - start.frac).abs() * time + pref);
                    if best.map_or(true, |b| c < b.0) {
                        best = Some((c, ti, d, true));
                    }
                }
            }
            // leave the start edge at its head node
            let head = g.d_head(d);
            for &b in g.out(head) {
                if b == d ^ 1 && g.info(d >> 1).driveway {
                    continue; // never turn around inside a driveway
                }
                if let Some(tc) = turn_cost(g, d, b, opts, &fix) {
                    let gb = ms(heading_pen + along_left * time + turn_w(tc, d, b));
                    let (_, in_gap) = gap_step(g, None, d, b);
                    let sb = (if in_gap.is_some() { b | IN_GAP } else { b }) | turned(d, b);
                    if gb < *gbest.get(&sb).unwrap_or(&i64::MAX) {
                        gbest.insert(sb, gb);
                        if let Some(x) = in_gap {
                            gaps.insert(sb, x);
                        }
                        parent.insert(sb, START ^ dir); // marks the start edge; the low bit says which direction
                        heap.push(Reverse((gb + h(head), gb, sb)));
                    }
                }
            }
        }

        // ---- A* over states: a directed edge, or a short link entered from a carriageway (`IN_GAP`)
        while let Some(Reverse((f, gc, st))) = heap.pop() {
            if best.is_some_and(|b| f >= b.0) {
                break;
            }
            if gc > *gbest.get(&st).unwrap_or(&i64::MAX) {
                continue;
            }
            let d = st & !(IN_GAP | TURNED);
            if let Some(ts) = target_of.get(&d) {
                for &ti in ts.iter().filter(|&&ti| st & TURNED == 0 || !tg[ti].no_uturn) {
                    let c = gc + ms(tg[ti].cost);
                    if best.map_or(true, |b| c < b.0) {
                        best = Some((c, ti, st, false));
                    }
                }
            }
            let on_gap = gaps.get(&st).copied();
            let head = g.d_head(d);
            let base = gc + ms(cost_of(d));
            for &b in g.out(head) {
                // Driveways, tracks, car parks and forecourts: drive in when the destination may lie inside, never
                // turn around in one, and come out onto a public road only when the route started inside.
                let (di, bi) = (g.info(d >> 1), g.info(b >> 1));
                if di.driveway && b == d ^ 1 {
                    continue;
                }
                if di.class == class::SERVICE && bi.class != class::SERVICE && !may_leave_service(g, &parent, st) {
                    continue;
                }
                // turning around through a gap in the median is a U-turn, with the same rules and penalty
                let (uturn, in_gap) = gap_step(g, on_gap, d, b);
                let gap = match on_gap {
                    Some(x) if uturn => match gap_uturn_cost(g, x.from, b, opts) {
                        Some(c) => c,
                        None => continue,
                    },
                    _ => 0.0,
                };
                if let Some(tc) = turn_cost(g, d, b, opts, &fix) {
                    let gb = base + ms(turn_w(tc, d, b) + gap);
                    let sb = (if in_gap.is_some() { b | IN_GAP } else { b }) | turned(d, b);
                    if gb < *gbest.get(&sb).unwrap_or(&i64::MAX) {
                        gbest.insert(sb, gb);
                        if let Some(x) = in_gap {
                            gaps.insert(sb, x);
                        }
                        parent.insert(sb, st);
                        heap.push(Reverse((gb + h(head), gb, sb)));
                    }
                }
            }
        }
        best.map(|b| (b, parent))
    };

    // The requested side on the destination's own street; then on a neighbouring street; then any side. A level
    // is skipped when it has no candidates or none can be reached (the side needs a turnaround that is not allowed).
    let levels = [(opts.side, true), (opts.side, false), (Side::Any, true), (Side::Any, false)];
    let mut had_targets = false;
    let mut found = None;
    let mut failed: Vec<u32> = Vec::new(); // targets of the last level that could not be reached
    for (want, own_only) in levels {
        let tg = targets(want, own_only);
        if tg.is_empty() {
            continue;
        }
        had_targets = true;
        let mut goal: Vec<u32> = tg.iter().map(|t| t.dedge).collect();
        goal.sort_unstable();
        goal.dedup();
        if goal == failed || !may_reach(g, &goal, start.edge, opts, &fix) {
            failed = goal;
            continue;
        }
        if let Some((b, parent)) = search(&tg) {
            found = Some((tg, b, parent, want));
            break;
        }
        failed = goal;
    }
    let Some((tg, best, parent, want)) = found else {
        return Err(if had_targets { RouteError::NoRoute } else { RouteError::NoRoadNearTarget });
    };

    let (cost, ti, last_state, single) = best;
    let last = last_state & !(IN_GAP | TURNED);
    let mut dedges = vec![last];
    if !single {
        let mut cur = last_state;
        loop {
            let p = parent[&cur];
            if p | 1 == START {
                dedges.push(start.edge * 2 + (!p & 1));
                break;
            }
            dedges.push(p & !(IN_GAP | TURNED));
            cur = p;
        }
        dedges.reverse();
    }
    let delay_s = dedges.windows(2).filter_map(|w| turn_cost(g, w[0], w[1], opts, &fix)).map(|c| c.1).sum();
    // a delay counts when the route leaves its edge through the end junction (as in `turn_cost`)
    let traffic_s = dedges[..dedges.len() - 1].iter().filter_map(|d| traffic.delay_s.get(d)).fold(0.0, |a, s| a + s);
    let t = &tg[ti];
    let end = tsnaps[t.snap].clone();
    let arrive_side = if beyond_dead_end(&end) { None } else { end.side_when_driving(last & 1) };
    // a track may end on the other side (no side demand there): report it as not satisfied
    let side_satisfied = opts.side == Side::Any || (want == opts.side && arrive_side.map_or(true, |s| s == opts.side));
    let start_turnaround = facing_away(dedges[0] & 1);
    Ok(Path { dedges, start, end, cost_s: cost as f64 / 1000.0, delay_s, traffic_s, arrive_side, side_satisfied, target_street_found, start_turnaround })
}

#[cfg(test)]
mod tests {
    use super::{snap_to, street_key};
    use crate::geo::P;

    #[test]
    fn snap_beyond_an_end_is_marked() {
        // an edge heading north, ~111 m long (1e-6 degrees of latitude is ~0.11 m)
        let pts = [P::new(48.0, 11.0), P::new(48.0005, 11.0), P::new(48.001, 11.0)];
        // beside the middle: not at an end
        let s = snap_to(7, &pts, P::new(48.0005, 11.0002));
        assert!(!s.at_end && s.seg == 0);
        // beyond the last node, 20 m east and 30 m further north: projected onto the end
        let s = snap_to(7, &pts, P::new(48.00127, 11.00027));
        assert!(s.at_end && s.frac == 1.0);
        // beside the first node, projected 0.2 m into the edge (pair 265 of the batch: frac 0.9999)
        let s = snap_to(7, &pts, P::new(48.0000018, 10.9997));
        assert!(s.at_end && s.frac > 0.0);
        // 1 m into the edge is on it
        let s = snap_to(7, &pts, P::new(48.000009, 10.9997));
        assert!(!s.at_end);
    }

    #[test]
    fn street_names_compare_loosely() {
        assert_eq!(street_key("Plinganserstraße"), street_key("plinganserstr."));
        assert_eq!(street_key("Plinganserstraße"), street_key("Plinganserstrasse"));
        assert_eq!(street_key("Sankt-Martin-Platz"), street_key("sankt martin platz"));
        assert_ne!(street_key("Plinganserstraße"), street_key("Steinerstraße"));
        assert!(street_key("").is_empty());
    }
}
