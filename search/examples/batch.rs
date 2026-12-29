//! Batch test of the router with real addresses from search.
//!
//! Samples address pairs by reverse-geocoding random points (about 40 % of the anchor points in Munich, the rest
//! across Oberbayern), pairs them in three straight-line bands (short < 5 km, medium 5-30 km, long 30-100 km), and
//! routes every pair four times: side right, left, any (fastest) and side right (shortest). One JSON line per run.
//!
//! ```sh
//! cd search && cargo run --release --example batch -- \
//!     --snr ../data/oberbayern.snr --idx ../data/oberbayern.idx --corrections ../data/corrections.toml \
//!     --n 300 --seed 20261210 --out runs.jsonl
//! ```
//!
//! The timed part is the `sidenav_router::plan` call only. Afterwards the same search is repeated through
//! `route::route` (deterministic, untimed) to look at the edges: where U-turns are and on what road class, which
//! road the route ends on, and whether the requested side existed on the destination's street at all.
use serde_json::{json, Value};
use sidenav_router::format::{class, Graph};
use sidenav_router::geo::{dist, P};
use sidenav_router::route::{self, street_key};
use sidenav_router::{corrections, plan, Lang, Optimize, Options, Side};
use sidenav_search::{Index, Kind, Place};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

const USAGE: &str = "usage: batch [--snr FILE] [--idx FILE] [--corrections FILE|none] [--n PAIRS] [--seed N] [--out FILE]
                    [--munich-share 0.4]";

/// Small deterministic PRNG (splitmix64), so a seed gives the same sample on every machine.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f()
    }
}

const MUNICH: (f64, f64, f64, f64) = (48.06, 48.20, 11.45, 11.70);
const OBB: (f64, f64, f64, f64) = (47.4, 48.95, 10.75, 13.1);
const BANDS: [(&str, f64, f64); 3] = [("short", 300.0, 5_000.0), ("medium", 5_000.0, 30_000.0), ("long", 30_000.0, 100_000.0)];

fn in_box(p: (f64, f64), b: (f64, f64, f64, f64)) -> bool {
    p.0 >= b.0 && p.0 <= b.1 && p.1 >= b.2 && p.1 <= b.3
}

/// The nearest address (house number) to a point, if any within tachyon's reverse radius.
fn address_near(idx: &Index, lat: f64, lon: f64) -> Option<Place> {
    idx.reverse(lat, lon, 10, "de").into_iter().find(|p| p.kind == Kind::Address && p.street.is_some())
}

fn random_address(idx: &Index, rng: &mut Rng, b: (f64, f64, f64, f64), tries: &mut u32) -> Place {
    loop {
        *tries += 1;
        let (lat, lon) = (rng.range(b.0, b.1), rng.range(b.2, b.3));
        if let Some(p) = address_near(idx, lat, lon) {
            return p;
        }
    }
}

/// An address at a straight-line distance within `band` of `a`, inside Oberbayern's box.
fn address_at(idx: &Index, rng: &mut Rng, a: &Place, band: (f64, f64), tries: &mut u32) -> Option<Place> {
    for _ in 0..400 {
        *tries += 1;
        // uniform in area between the band radii
        let r = (rng.range(band.0 * band.0, band.1 * band.1)).sqrt();
        let th = rng.range(0.0, std::f64::consts::TAU);
        let lat = a.lat + r * th.cos() / 111_320.0;
        let lon = a.lon + r * th.sin() / (111_320.0 * a.lat.to_radians().cos());
        if !in_box((lat, lon), OBB) {
            continue;
        }
        if let Some(p) = address_near(idx, lat, lon) {
            let d = dist(P::new(a.lat, a.lon), P::new(p.lat, p.lon));
            if d >= band.0 && d < band.1 && (p.lat, p.lon) != (a.lat, a.lon) {
                return Some(p);
            }
        }
    }
    None
}

fn class_name(c: u8) -> &'static str {
    match c {
        class::MOTORWAY => "motorway",
        class::TRUNK => "trunk",
        class::PRIMARY => "primary",
        class::SECONDARY => "secondary",
        class::TERTIARY => "tertiary",
        class::UNCLASSIFIED => "unclassified",
        class::RESIDENTIAL => "residential",
        class::LIVING_STREET => "living_street",
        class::SERVICE => "service",
        _ => "other",
    }
}

fn edge_json(g: &Graph, e: u32) -> Value {
    let i = g.info(e);
    let deg = |n: u32| g.out(n).len();
    json!({
        "edge": e, "name": g.edge_name(e), "ref": g.edge_ref(e), "class": class_name(i.class),
        "speed_fwd": i.speed_fwd, "speed_bwd": i.speed_bwd, "oneway": i.speed_fwd == 0 || i.speed_bwd == 0,
        "driveway": i.driveway, "link": i.link, "roundabout": i.roundabout, "len_m": g.edge_len_m(e),
        "out_deg_from": deg(g.edge_from(e)), "out_deg_to": deg(g.edge_to(e)),
    })
}

fn place_json(p: &Place) -> Value {
    json!({"lat": p.lat, "lon": p.lon, "label": p.label(), "street": p.street, "osm_tag": p.osm_tag})
}

/// What the destination's street offers for the requested side, replicating the candidate rule of `route::route`
/// with its public pieces (snap, street_key, Snap::side_when_driving): how many directed edges of the own street
/// (and of neighbouring streets within 20 m) would be valid final states for `side`.
fn side_candidates(g: &Graph, to: P, target: Option<&str>, side: Side) -> Value {
    let snaps = route::snap(g, to, 300.0);
    let Some(nearest) = snaps.first().map(|s| s.dist) else { return json!(null) };
    let key = target.map(street_key).filter(|k| !k.is_empty());
    let own_key = match &key {
        Some(k) if snaps.iter().any(|s| street_key(g.edge_name(s.edge)) == *k) => k.clone(),
        _ => street_key(g.edge_name(snaps[0].edge)),
    };
    let is_own = |s: &route::Snap, i: usize| if own_key.is_empty() { i == 0 } else { street_key(g.edge_name(s.edge)) == own_key };
    let (mut own_dirs, mut own_side, mut near_side, mut own_edges, mut own_oneway, mut own_centre) = (0, 0, 0, 0, 0, 0);
    let mut own_classes: Vec<&str> = Vec::new();
    for (i, s) in snaps.iter().enumerate() {
        let own = is_own(s, i);
        if !own && s.dist > nearest + 20.0 {
            continue;
        }
        if own {
            own_edges += 1;
            let inf = g.info(s.edge);
            if inf.speed_fwd == 0 || inf.speed_bwd == 0 {
                own_oneway += 1;
            }
            if s.dist < 1.5 {
                own_centre += 1;
            }
            let c = class_name(inf.class);
            if !own_classes.contains(&c) {
                own_classes.push(c);
            }
        }
        for dir in 0..2u32 {
            if g.d_speed_kmh(s.edge * 2 + dir) == 0 {
                continue;
            }
            let ok = side == Side::Any || s.side_when_driving(dir).map_or(true, |x| x == side);
            if own {
                own_dirs += 1;
                own_side += ok as u32;
            } else {
                near_side += ok as u32;
            }
        }
    }
    json!({
        "own_key": own_key, "nearest_m": nearest, "own_edges": own_edges, "own_oneway_edges": own_oneway,
        "own_on_centreline": own_centre, "own_drivable_dirs": own_dirs, "own_side_dirs": own_side,
        "neighbour_side_dirs": near_side, "own_classes": own_classes,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!("{USAGE}");
        return;
    }
    let snr = PathBuf::from(arg("--snr").unwrap_or("../data/oberbayern.snr".into()));
    let idxp = PathBuf::from(arg("--idx").unwrap_or("../data/oberbayern.idx".into()));
    let corr = arg("--corrections").unwrap_or("../data/corrections.toml".into());
    let n: usize = arg("--n").and_then(|s| s.parse().ok()).unwrap_or(300);
    let seed: u64 = arg("--seed").and_then(|s| s.parse().ok()).unwrap_or(20261210);
    let munich_share: f64 = arg("--munich-share").and_then(|s| s.parse().ok()).unwrap_or(0.4);
    let out = PathBuf::from(arg("--out").unwrap_or("runs.jsonl".into()));

    let g = Graph::open(&snr).unwrap_or_else(|e| panic!("{}: {e}", snr.display()));
    let idx = Index::open(&idxp).unwrap_or_else(|e| panic!("{}: {e}", idxp.display()));
    let mut base = Options::default();
    if corr != "none" {
        let text = std::fs::read_to_string(&corr).unwrap_or_else(|e| panic!("{corr}: {e}"));
        base.corrections = corrections::parse(&text).unwrap_or_else(|e| panic!("{corr}: {e}"));
        let un = corrections::resolve(&g, &base.corrections).unmatched;
        eprintln!("corrections: {} loaded, {} unmatched", base.corrections.len(), un.len());
    }

    // ---- sampling
    let mut rng = Rng(seed);
    let t0 = Instant::now();
    let mut pairs: Vec<(usize, &str, Place, Place, bool, bool)> = Vec::new(); // id, band, from, to, anchor in Munich, anchor is dest
    let (mut tries, mut failed_pairs) = (0u32, 0u32);
    while pairs.len() < n {
        let i = pairs.len() + failed_pairs as usize;
        let (band, lo, hi) = BANDS[pairs.len() % 3];
        let munich = rng.f() < munich_share;
        let anchor = random_address(&idx, &mut rng, if munich { MUNICH } else { OBB }, &mut tries);
        let Some(other) = address_at(&idx, &mut rng, &anchor, (lo, hi), &mut tries) else {
            failed_pairs += 1;
            continue;
        };
        let anchor_is_dest = rng.f() < 0.5;
        let (from, to) = if anchor_is_dest { (other, anchor) } else { (anchor, other) };
        pairs.push((i, band, from, to, munich, anchor_is_dest));
    }
    eprintln!("sampled {} pairs in {:.1?} ({} reverse lookups, {} anchors without a partner)", pairs.len(), t0.elapsed(), tries, failed_pairs);

    // ---- routing
    let mut f = std::io::BufWriter::new(std::fs::File::create(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display())));
    let modes: [(&str, Side, Optimize); 4] =
        [("right", Side::Right, Optimize::Time), ("left", Side::Left, Optimize::Time), ("any", Side::Any, Optimize::Time), ("dist_right", Side::Right, Optimize::Distance)];
    let mut count = HashMap::<&str, (u32, u32)>::new();
    for (pi, (id, band, from, to, munich, anchor_is_dest)) in pairs.iter().enumerate() {
        let (pf, pt) = (P::new(from.lat, from.lon), P::new(to.lat, to.lon));
        let straight = dist(pf, pt);
        let dest = to.destination();
        for (mode, side, opt) in modes {
            let opts = Options { side, optimize: opt, target_street: dest.target_street.clone(), ..base.clone() };
            let t = Instant::now();
            let r = plan(&g, pf, P::new(dest.lat, dest.lon), &opts, Lang::De);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            let mut rec = json!({
                "pair": id, "band": band, "mode": mode, "side": side, "optimize": opt,
                "anchor_munich": munich, "anchor_is_dest": anchor_is_dest,
                "from": place_json(from), "to": place_json(to), "target_street": dest.target_street,
                "straight_m": straight, "ms": ms, "ok": r.is_ok(),
            });
            let c = count.entry(mode).or_default();
            c.0 += 1;
            match r {
                Err(e) => {
                    c.1 += 1;
                    rec["error"] = json!(e.to_string());
                }
                Ok(r) => {
                    let uturn_steps: Vec<Value> = r
                        .steps
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| {
                            let t = s.text.to_lowercase();
                            matches!(s.kind, sidenav_router::guide::Kind::Uturn) || t.contains("wenden") || t.contains("u-turn")
                        })
                        .map(|(i, s)| json!({"step": i, "kind": s.kind, "text": s.text, "at_m": s.at_m, "lat": s.location.lat, "lon": s.location.lon, "road": s.road}))
                        .collect();
                    let last_road = r.steps.last().map(|s| s.road.clone()).unwrap_or_default();
                    rec["distance_m"] = json!(r.distance_m);
                    rec["duration_s"] = json!(r.duration_s);
                    rec["side_satisfied"] = json!(r.side_satisfied);
                    rec["arrive_side"] = json!(r.arrive_side);
                    rec["target_street_found"] = json!(r.target_street_found);
                    rec["steps"] = json!(r.steps.len());
                    rec["detour"] = json!(if straight > 1.0 { r.distance_m / straight } else { 0.0 });
                    rec["uturn_steps"] = json!(uturn_steps);
                    rec["last_road"] = json!(last_road);
                    // lane advice: per manoeuvre its modifier, the lanes on its approach (0 = not mapped), whether they have arrows,
                    // and the advice given
                    rec["lanes"] = json!(r
                        .steps
                        .iter()
                        .filter(|s| !matches!(s.kind, sidenav_router::guide::Kind::Depart | sidenav_router::guide::Kind::Arrive))
                        .map(|s| json!({"kind": s.kind, "modifier": s.modifier, "n": s.approach_lanes, "arrows": s.approach_arrows,
                            "advice": s.lanes.is_some(), "say": s.say_lanes, "lat": s.location.lat, "lon": s.location.lon}))
                        .collect::<Vec<_>>());
                    rec["instructions"] = json!(r.steps.iter().map(|s| format!("{} [{:.0} m]", s.text, s.distance_m)).collect::<Vec<_>>());
                    // ---- the same search again, untimed, for the edges behind the route
                    if let Ok(path) = route::route(&g, pf, P::new(dest.lat, dest.lon), &opts) {
                        let last = *path.dedges.last().unwrap();
                        let last_name = g.edge_name(last >> 1).to_string();
                        rec["last_edge"] = edge_json(&g, last >> 1);
                        rec["end_snap_m"] = json!(path.end.dist);
                        rec["start_edge"] = edge_json(&g, path.start.edge);
                        rec["start_snap_m"] = json!(path.start.dist);
                        rec["last_matches_target"] = json!(dest.target_street.as_deref().map(|t| street_key(t) == street_key(&last_name)));
                        let mut uts = Vec::new();
                        let mut at = 0.0;
                        for (k, w) in path.dedges.windows(2).enumerate() {
                            at += if k == 0 { 0.0 } else { g.edge_len_m(w[0] >> 1) };
                            if w[0] ^ 1 == w[1] {
                                let node = g.d_head(w[0]);
                                let np = g.node(node);
                                let mut e = edge_json(&g, w[0] >> 1);
                                e["at_node"] = json!([np.lat, np.lon]);
                                e["node_out_deg"] = json!(g.out(node).len());
                                e["dead_end"] = json!(g.out(node).len() <= 1);
                                e["approx_at_m"] = json!(at);
                                e["path_index"] = json!(k);
                                e["of"] = json!(path.dedges.len());
                                uts.push(e);
                            }
                        }
                        rec["uturns"] = json!(uts);
                        // turnarounds through a gap between two carriageways (route::gap_uturns)
                        let xs: Vec<Value> = route::gap_uturns(&g, &path.dedges)
                            .into_iter()
                            .map(|(i, j)| {
                                let (a, b) = (path.dedges[i], path.dedges[j]);
                                let np = g.node(g.d_head(a));
                                let c = g.info(a >> 1).class.min(g.info(b >> 1).class);
                                let gap_m: f64 = path.dedges[i + 1..j].iter().map(|&d| g.edge_len_m(d >> 1)).sum();
                                json!({"class": class_name(c), "road": g.edge_name(a >> 1), "gap_m": gap_m, "at_node": [np.lat, np.lon]})
                            })
                            .collect();
                        rec["crossovers"] = json!(xs);
                        rec["n_dedges"] = json!(path.dedges.len());
                        let driveways = path.dedges.iter().enumerate().filter(|(_, &d)| g.info(d >> 1).driveway).map(|(i, _)| i).collect::<Vec<_>>();
                        rec["driveway_idx"] = json!(driveways);
                        let service = path.dedges.iter().filter(|&&d| g.info(d >> 1).class == class::SERVICE).map(|&d| g.edge_len_m(d >> 1)).sum::<f64>();
                        rec["service_m"] = json!(service);
                        // service roads driven between two public roads (car parks, forecourts, alleys): a way
                        // through, or a turnaround when the route comes back out onto the road it left
                        let mut passes = Vec::new();
                        let mut k = 0;
                        while k < path.dedges.len() {
                            let svc = |d: u32| g.info(d >> 1).class == class::SERVICE;
                            if !svc(path.dedges[k]) {
                                k += 1;
                                continue;
                            }
                            let i = k;
                            while k < path.dedges.len() && svc(path.dedges[k]) {
                                k += 1;
                            }
                            if i > 0 && k < path.dedges.len() {
                                let (a, b) = (path.dedges[i - 1], path.dedges[k]);
                                let np = g.node(g.d_tail(path.dedges[i]));
                                let len: f64 = path.dedges[i..k].iter().map(|&d| g.edge_len_m(d >> 1)).sum();
                                passes.push(json!({
                                    "from_road": g.edge_name(a >> 1), "to_road": g.edge_name(b >> 1),
                                    "same_road": a >> 1 == b >> 1 || (!g.edge_name(a >> 1).is_empty() && g.edge_name(a >> 1) == g.edge_name(b >> 1)),
                                    "len_m": len, "at_node": [np.lat, np.lon],
                                }));
                            }
                        }
                        rec["service_passes"] = json!(passes);
                    }
                    if side != Side::Any && !r.side_satisfied {
                        rec["side_candidates"] = side_candidates(&g, P::new(dest.lat, dest.lon), dest.target_street.as_deref(), side);
                    }
                }
            }
            writeln!(f, "{}", rec).unwrap();
        }
        if (pi + 1) % 25 == 0 {
            eprintln!("{} / {} pairs routed ({:.0?})", pi + 1, pairs.len(), t0.elapsed());
            f.flush().unwrap();
        }
    }
    f.flush().unwrap();
    for (m, (all, err)) in &count {
        eprintln!("{m}: {all} runs, {err} without a route");
    }
    eprintln!("wrote {}", out.display());
}
