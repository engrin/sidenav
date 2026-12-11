//! Destination-side tests on real data. Needs `data/bremen.snr` (see README); skipped when it is missing.

use sidenav_router::format::class;
use sidenav_router::geo::{bearing, dist};
use sidenav_router::{plan, Graph, Lang, Options, Side, P};
use std::path::PathBuf;

fn graph() -> Option<Graph> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/bremen.snr");
    if !p.exists() {
        eprintln!("skipping: {} not found", p.display());
        return None;
    }
    Some(Graph::open(&p).unwrap())
}

/// Point `m` metres from `p` in compass direction `b`.
fn offset(p: P, b: f64, m: f64) -> P {
    let r = b.to_radians();
    P::new(p.lat + m * r.cos() / 111_195.0, p.lon + m * r.sin() / (111_195.0 * p.lat.to_radians().cos()))
}

/// Two-way residential/tertiary streets with a destination placed 12 m to the right of their from->to direction.
fn cases(g: &Graph, n: usize) -> Vec<(u32, P)> {
    let mut v = Vec::new();
    let mut e = 7u32;
    while v.len() < n && (e as usize) < g.edge_count() {
        let i = g.info(e);
        if i.speed_fwd > 0
            && i.speed_bwd > 0
            && !i.island
            && !i.roundabout
            && matches!(i.class, class::RESIDENTIAL | class::TERTIARY | class::UNCLASSIFIED)
            && g.edge_len_m(e) > 80.0
        {
            let pts = g.edge_points(e);
            let k = (pts.len() - 1) / 2;
            let (a, b) = (pts[k], pts[k + 1]);
            // Bremen city only: Bremerhaven is not connected to it inside the Bremen extract
            if dist(a, b) > 30.0 && a.lat < 53.25 {
                let mid = P::new((a.lat + b.lat) / 2.0, (a.lon + b.lon) / 2.0);
                v.push((e, offset(mid, bearing(a, b) + 90.0, 12.0)));
            }
        }
        e += 11; // spread the sample over the whole file
    }
    v
}

#[test]
fn arrives_on_requested_side() {
    let Some(g) = graph() else { return };
    let cases = cases(&g, 150);
    assert!(cases.len() >= 100, "only {} test streets found", cases.len());
    let mut checked = 0;
    let mut differs = 0;
    for (i, &(_, target)) in cases.iter().enumerate() {
        // start at another test street, some way off
        let (_, from) = cases[(i + 37) % cases.len()];
        let mut last_dir = Vec::new();
        for side in [Side::Right, Side::Left] {
            let opts = Options { side, ..Options::default() };
            let r = match plan(&g, from, target, &opts, Lang::De) {
                Ok(r) => r,
                Err(e) => panic!("case {i} {side:?}: {e}: --from {},{} --to {},{}", from.lat, from.lon, target.lat, target.lon),
            };
            assert!(r.side_satisfied, "case {i}: {side:?} side not reachable on a two-way street: --from {},{} --to {},{}", from.lat, from.lon, target.lat, target.lon);
            assert_eq!(r.arrive_side, Some(side), "case {i}: asked for {side:?}");
            let last = r.steps.last().unwrap();
            let expect = if side == Side::Right { "rechts" } else { "links" };
            assert!(last.text.contains(expect), "case {i}: arrival text {:?}", last.text);
            last_dir.push(last.bearing_before);
        }
        // the two routes must reach the street from opposite directions
        let diff = sidenav_router::geo::turn_angle(last_dir[0], last_dir[1]).abs();
        if diff > 120.0 {
            differs += 1;
        }
        checked += 1;
    }
    assert!(differs * 100 >= checked * 95, "only {differs} of {checked} right/left pairs approach from opposite directions");
}

#[test]
fn one_way_street_falls_back_and_says_so() {
    let Some(g) = graph() else { return };
    // a one-way residential street: one of the two sides is impossible
    let e = (0..g.edge_count() as u32)
        .find(|&e| {
            let i = g.info(e);
            i.speed_fwd > 0 && i.speed_bwd == 0 && !i.island && !i.roundabout && i.class == class::RESIDENTIAL && g.edge_len_m(e) > 80.0
        })
        .expect("a one-way street");
    let pts = g.edge_points(e);
    let k = (pts.len() - 1) / 2;
    let (a, b) = (pts[k], pts[k + 1]);
    let mid = P::new((a.lat + b.lat) / 2.0, (a.lon + b.lon) / 2.0);
    let target = offset(mid, bearing(a, b) + 90.0, 12.0); // right of the only allowed direction
    let from = offset(mid, 45.0, 1500.0);
    let right = plan(&g, from, target, &Options { side: Side::Right, ..Options::default() }, Lang::En).unwrap();
    assert!(right.side_satisfied);
    assert_eq!(right.arrive_side, Some(Side::Right));
    let left = plan(&g, from, target, &Options { side: Side::Left, ..Options::default() }, Lang::En);
    if let Ok(left) = left {
        // either a parallel street gives the left side, or it falls back and reports it
        assert!(left.arrive_side == Some(Side::Left) || !left.side_satisfied);
    }
}

#[test]
fn random_routes_do_not_fail() {
    let Some(g) = graph() else { return };
    let cases = cases(&g, 120);
    let mut ok = 0;
    for i in 0..cases.len() {
        let from = cases[i].1;
        let to = cases[(i * 7 + 13) % cases.len()].1;
        if let Ok(r) = plan(&g, from, to, &Options::default(), Lang::En) {
            assert!(r.distance_m > 0.0 || dist(from, to) < 100.0);
            assert!(r.steps.len() >= 2);
            ok += 1;
        }
    }
    assert!(ok * 100 >= cases.len() * 97, "{ok} of {} routes found", cases.len());
}
