//! Live traffic from the Autobahn GmbH des Bundes (`verkehr.autobahn.de/o/autobahn/{road}/services/{warning,closure}`).
//! The service has no published licence and no support: best effort, online only, "ohne Gewähr".
//!
//! Records become routing corrections (`sidenav_router::corrections`), matched by position and direction of travel
//! like the user's own, but to motorways and trunk roads and their ramps only (`corrections::resolve_traffic`):
//! - a closure (closure service `CLOSURE` / `CLOSURE_ENTRY_EXIT`, or any record with `isBlocked`): `avoid` points
//!   along its line, each with the line's local heading, so the other carriageway stays open;
//! - a jam (a warning with `delayTimeValue` minutes): its delay spread along its line, in the direction of travel
//!   (the line runs with the traffic): each point of the line every [`STEP_M`] that lies on a road gets the delay
//!   times its share of the line's length, so a route that joins the jam half-way pays the rest of it.
//!
//! Roadworks, weight limits, future records and warnings without a delay are ignored.

use serde_json::{json, Value};
use sidenav_router::corrections::{self, Correction, Kind};
use sidenav_router::geo::{bearing, dist, P};
use sidenav_router::Graph;
use std::collections::{HashMap, HashSet};

/// Distance between the avoid points of a closure, metres.
const STEP_M: f64 = 100.0;
/// Avoid points keep this far from the ends of a closure: at a ramp's ends the main carriageway is close and runs the
/// same way, and must stay open.
const END_M: f64 = 25.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Jam,
    Closure,
}

/// A record in use: on a road of the region.
#[derive(Clone, Debug)]
pub struct Event {
    pub id: String,
    pub kind: EventKind,
    pub title: String,
    pub subtitle: String,
    /// Jams: the delay; closures: 0.
    pub delay_s: f64,
    /// Points along the line every [`STEP_M`], first and last included, in the direction of travel.
    pub line: Vec<P>,
}

/// What a set of answers gave.
#[derive(Debug, Default)]
pub struct Overlay {
    pub events: Vec<Event>,
    pub corrections: Vec<Correction>,
    /// Distinct records read.
    pub records: usize,
    /// Records outside the region's bounding box.
    pub outside: usize,
    /// Records that are neither a jam nor a closure (roadworks, warnings without delay, future, weight limits, …).
    pub ignored: usize,
    /// Jams and closures inside the box that lie on no road of the region.
    pub unmatched: usize,
}

impl Overlay {
    pub fn summary(&self) -> Value {
        let events: Vec<Value> = self
            .events
            .iter()
            .map(|e| {
                json!({
                    "id": e.id,
                    "kind": if e.kind == EventKind::Jam { "jam" } else { "closure" },
                    "title": e.title,
                    "subtitle": e.subtitle,
                    "delay_s": e.delay_s,
                    "line": e.line.iter().map(|p| [round(p.lat), round(p.lon)]).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({
            "ok": true,
            "records": self.records,
            "outside": self.outside,
            "ignored": self.ignored,
            "unmatched": self.unmatched,
            "events": events,
        })
    }
}

fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// The region's box: [min_lat, min_lon, max_lat, max_lon].
pub fn bbox(g: &Graph) -> [f64; 4] {
    let s = &g.grid;
    let e7 = 1e-7;
    [
        s.min_lat as f64 * e7,
        s.min_lon as f64 * e7,
        (s.min_lat as f64 + s.cell as f64 * s.ny as f64) * e7,
        (s.min_lon as f64 + s.cell as f64 * s.nx as f64) * e7,
    ]
}

/// The motorway numbers in the region ("A9", "A99", "A995"), from the refs of its motorway edges, sorted. Only refs
/// written the German way, "A 9": Austria's motorways in the extract are tagged "A1", "A12" and are not in the service.
pub fn motorways(g: &Graph) -> Vec<String> {
    let mut seen = HashSet::new();
    for e in 0..g.edge_count() as u32 {
        let i = g.info(e);
        if i.class != sidenav_router::format::class::MOTORWAY || i.link {
            continue;
        }
        let r = g.edge_ref(e);
        if r.is_empty() || seen.contains(r) {
            continue;
        }
        seen.insert(r.to_string());
    }
    let mut out: Vec<String> = seen
        .iter()
        .flat_map(|r| r.split(';'))
        .filter_map(|t| t.trim().strip_prefix("A "))
        .filter(|n| n.starts_with(|c: char| c.is_ascii_digit()) && n.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|n| format!("A{n}"))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    out.sort_by_key(|r| (r.len(), r.clone()));
    out
}

/// Reads the service answers (a JSON array of the objects the service returns, `{"warning":[…]}`,
/// `{"closure":[…]}`, …) and matches their jams and closures to the region.
pub fn read(g: &Graph, answers: &str) -> Result<Overlay, String> {
    let v: Value = serde_json::from_str(answers).map_err(|e| e.to_string())?;
    let answers = match v {
        Value::Array(a) => a,
        o @ Value::Object(_) => vec![o],
        _ => return Err("JSON array of service answers expected".into()),
    };
    let [s, w, n, e] = bbox(g);
    let inside = |p: &P| p.lat >= s && p.lat <= n && p.lon >= w && p.lon <= e;
    let mut o = Overlay::default();
    let mut seen = HashSet::new();
    for a in &answers {
        let Some(a) = a.as_object() else { continue };
        for (service, list) in a {
            for r in list.as_array().into_iter().flatten() {
                let id = r["identifier"].as_str().unwrap_or_default().to_string();
                if !id.is_empty() && !seen.insert(id.clone()) {
                    continue; // the same record under another road
                }
                o.records += 1;
                let line = line(r);
                if !line.iter().any(inside) {
                    o.outside += 1;
                    continue;
                }
                let Some((kind, delay_s, ramp)) = classify(service, r) else {
                    o.ignored += 1;
                    continue;
                };
                if line.len() < 2 {
                    o.unmatched += 1; // a point alone has no direction
                    continue;
                }
                let pts = samples(&line);
                let found = match kind {
                    EventKind::Closure => {
                        // a closed ramp's line goes on along the motorway it joins: only its points on a ramp
                        let used: Vec<Correction> = inner_samples(&line)
                            .into_iter()
                            .map(|(p, h)| fix(Kind::Avoid, p, h, None))
                            .filter(|c| {
                                let r = corrections::resolve_traffic(g, std::slice::from_ref(c));
                                r.avoid.iter().any(|&d| !ramp || g.info(d >> 1).link)
                            })
                            .collect();
                        let any = !used.is_empty();
                        o.corrections.extend(used);
                        any
                    }
                    EventKind::Jam => {
                        let used = spread(g, &pts, delay_s);
                        let any = !used.is_empty();
                        o.corrections.extend(used);
                        any
                    }
                };
                if !found {
                    o.unmatched += 1;
                    continue;
                }
                o.events.push(Event {
                    id,
                    kind,
                    title: r["title"].as_str().unwrap_or_default().trim().to_string(),
                    subtitle: r["subtitle"].as_str().unwrap_or_default().trim().to_string(),
                    delay_s: if kind == EventKind::Jam { delay_s } else { 0.0 },
                    line: pts.iter().map(|&(p, _)| p).collect(),
                });
            }
        }
    }
    Ok(o)
}

/// A jam's delay spread over the points along its line ([`samples`]): each point stands for the line around it, half
/// a step on both sides (half that at the ends), and gets that share of `delay_s`. Points that lie on no road (outside
/// the region) are dropped with their share. Points on the same directed edge add up into one delay on it, placed at
/// the first of them, so every share counts once and the delays on the line add up to `delay_s` at most.
fn spread(g: &Graph, pts: &[(P, f64)], delay_s: f64) -> Vec<Correction> {
    let n = (pts.len() - 1) as f64;
    let mut order: Vec<u32> = Vec::new();
    let mut on: HashMap<u32, Correction> = HashMap::new();
    for (k, &(p, h)) in pts.iter().enumerate() {
        let share = if k == 0 || k == pts.len() - 1 { 0.5 / n } else { 1.0 / n };
        let c = fix(Kind::Delay, p, h, Some(delay_s * share));
        let Some(&d) = corrections::resolve_traffic(g, std::slice::from_ref(&c)).delay_s.keys().next() else { continue };
        match on.get_mut(&d) {
            Some(first) => *first.seconds.as_mut().unwrap() += delay_s * share,
            None => {
                order.push(d);
                on.insert(d, c);
            }
        }
    }
    order.iter().map(|d| on.remove(d).unwrap()).collect()
}

/// A jam with its delay in seconds, a closure (and whether it closes a ramp only), or nothing to route by.
fn classify(service: &str, r: &Value) -> Option<(EventKind, f64, bool)> {
    if r["future"].as_bool() == Some(true) {
        return None;
    }
    let blocked = r["isBlocked"] == "true" || r["isBlocked"] == true;
    let display = r["display_type"].as_str().unwrap_or_default();
    if service == "closure" && display == "CLOSURE_ENTRY_EXIT" {
        return Some((EventKind::Closure, 0.0, true));
    }
    if blocked || (service == "closure" && display == "CLOSURE") {
        return Some((EventKind::Closure, 0.0, false));
    }
    if service != "warning" {
        return None;
    }
    let minutes = match &r["delayTimeValue"] {
        Value::String(s) => s.trim().parse::<f64>().ok(),
        v => v.as_f64(),
    }?;
    (minutes > 0.0).then_some((EventKind::Jam, minutes * 60.0, false))
}

/// The record's line ([lat, lon]), or its point alone.
fn line(r: &Value) -> Vec<P> {
    let coords = r["geometry"]["coordinates"].as_array();
    let mut pts: Vec<P> = coords
        .into_iter()
        .flatten()
        .filter_map(|c| Some(P::new(num(&c[1])?, num(&c[0])?)))
        .collect();
    pts.dedup();
    if pts.is_empty() {
        if let (Some(lat), Some(lon)) = (num(&r["coordinate"]["lat"]), num(&r["coordinate"]["long"])) {
            pts.push(P::new(lat, lon));
        }
    }
    pts
}

/// A number, also when sent as a string (the service does both).
fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())
}

fn fix(kind: Kind, p: P, heading: f64, seconds: Option<f64>) -> Correction {
    Correction { kind, at: [p.lat, p.lon], heading: Some(heading), seconds, note: None }
}

/// The point `at` metres along the line, with the heading of the segment it lies on.
fn along(line: &[P], at: f64) -> (P, f64) {
    let mut left = at;
    for w in line.windows(2) {
        let l = dist(w[0], w[1]);
        if l <= 0.0 {
            continue;
        }
        if left <= l {
            let k = left / l;
            let p = P::new(w[0].lat + k * (w[1].lat - w[0].lat), w[0].lon + k * (w[1].lon - w[0].lon));
            return (p, bearing(w[0], w[1]));
        }
        left -= l;
    }
    let n = line.len();
    (line[n - 1], bearing(line[n - 2], line[n - 1]))
}

fn length(line: &[P]) -> f64 {
    line.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// Points every [`STEP_M`] along the line, its start and end included.
fn samples(line: &[P]) -> Vec<(P, f64)> {
    let len = length(line);
    let n = (len / STEP_M).ceil().max(1.0) as usize;
    (0..=n).map(|i| along(line, len * i as f64 / n as f64)).collect()
}

/// Points at most [`STEP_M`] apart, [`END_M`] in from both ends (the middle alone on a short line).
fn inner_samples(line: &[P]) -> Vec<(P, f64)> {
    let len = length(line);
    if len <= 2.0 * END_M {
        return vec![along(line, len / 2.0)];
    }
    let inner = len - 2.0 * END_M;
    let n = (inner / STEP_M).ceil().max(1.0) as usize;
    (0..=n).map(|i| along(line, END_M + inner * i as f64 / n as f64)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_are_classified() {
        let w = |v: Value| classify("warning", &v);
        assert_eq!(w(json!({"delayTimeValue": "15", "abnormalTrafficType": "QUEUING_TRAFFIC"})), Some((EventKind::Jam, 900.0, false)));
        assert_eq!(w(json!({"delayTimeValue": "8", "isBlocked": "false"})), Some((EventKind::Jam, 480.0, false)));
        assert_eq!(w(json!({"isBlocked": "false"})), None); // a warning without delay (weather, an old accident)
        assert_eq!(w(json!({"delayTimeValue": "0"})), None);
        assert_eq!(w(json!({"isBlocked": "true"})), Some((EventKind::Closure, 0.0, false)));
        assert_eq!(w(json!({"isBlocked": "true", "future": true})), None);
        let c = |d: &str| classify("closure", &json!({"display_type": d, "isBlocked": "false"}));
        assert_eq!(c("CLOSURE"), Some((EventKind::Closure, 0.0, false)));
        assert_eq!(c("CLOSURE_ENTRY_EXIT"), Some((EventKind::Closure, 0.0, true)));
        assert_eq!(c("WEIGHT_LIMIT_35"), None); // lorries only
        assert_eq!(classify("roadworks", &json!({"display_type": "ROADWORKS", "isBlocked": "false"})), None);
        assert_eq!(classify("roadworks", &json!({"display_type": "ROADWORKS", "isBlocked": "true"})), Some((EventKind::Closure, 0.0, false)));
    }

    #[test]
    fn samples_cover_the_line() {
        let line = [P::new(48.0, 11.0), P::new(48.0, 11.01)]; // ~745 m east
        let s = samples(&line);
        assert_eq!(s.len(), 9);
        assert_eq!(s[0].0, line[0]);
        assert!(dist(s[8].0, line[1]) < 0.01);
        assert!(s.iter().all(|&(_, h)| (h - 90.0).abs() < 0.5));
        let inner = inner_samples(&line);
        assert!(dist(inner[0].0, line[0]) > 24.0 && dist(inner.last().unwrap().0, line[1]) > 24.0);
        assert!(inner.windows(2).all(|w| dist(w[0].0, w[1].0) <= STEP_M + 0.01));
        assert_eq!(inner_samples(&[P::new(48.0, 11.0), P::new(48.0, 11.0003)]).len(), 1); // 22 m: the middle
    }
}
