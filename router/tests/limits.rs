//! Posted speed limits along a route, on real data: `data/oberbayern.snr`; skipped when it is missing.

use sidenav_router::format::LIMIT_NONE;
use sidenav_router::geo::dist;
use sidenav_router::{plan, Graph, Lang, Options, Route, P};
use std::path::PathBuf;

fn graph() -> Option<Graph> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/oberbayern.snr");
    if !p.exists() {
        eprintln!("skipping: {} not found", p.display());
        return None;
    }
    Some(Graph::open(&p).unwrap())
}

/// Metres along the route's geometry to the point nearest `p`, and how far `p` is from it.
fn along(r: &Route, p: P) -> (f64, f64) {
    let (mut at, mut best) = (0.0, (0.0, f64::MAX));
    for w in r.geometry.windows(2) {
        let len = dist(w[0], w[1]);
        for k in 0..=10 {
            let t = k as f64 / 10.0;
            let q = P::new(w[0].lat + t * (w[1].lat - w[0].lat), w[0].lon + t * (w[1].lon - w[0].lon));
            let d = dist(q, p);
            if d < best.1 {
                best = (at + t * len, d);
            }
        }
        at += len;
    }
    best
}

fn limit_at(r: &Route, m: f64) -> u8 {
    r.limits.iter().rev().find(|l| l.0 <= m).map_or(0, |l| l.1)
}

#[test]
fn landsberg_to_munich_over_the_a96() {
    let Some(g) = graph() else { return };
    let r = plan(&g, P::new(48.049810, 10.877640), P::new(48.092040, 11.507760), &Options::default(), Lang::De).unwrap();
    let l = &r.limits;
    assert_eq!(l[0].0, 0.0);
    assert!(l.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 != w[1].1), "{l:?}");
    assert!(l.last().unwrap().0 < r.distance_m);

    // checked against the OSM ways (maxspeed tag in brackets)
    for (p, want) in [
        (P::new(48.060398, 10.883139), 120),        // A 96 by Landsberg, ways 10758972 / 289422524 (120)
        (P::new(48.062125, 10.98739), LIMIT_NONE),  // A 96, ways 39405770 / 289422523 (none, both carriageways)
        (P::new(48.075382, 11.102296), 100),        // A 96 eastbound by Inning (100 and maxspeed:variable=yes)
        (P::new(48.129288, 11.426948), 80),         // A 96 at the Gräfelfing tunnel, way 29265257 (80)
        (P::new(48.094298, 11.506217), 50),         // Kistlerhofstraße, way 37428976 (50)
        (P::new(48.092137, 11.507409), 30),         // Staffelseestraße, way 653173957 (30)
    ] {
        let (m, off) = along(&r, p);
        assert!(off < 30.0, "{p:?} is {off:.0} m off the route");
        assert_eq!(limit_at(&r, m), want, "at {m:.0} m ({p:?})");
    }

    // nearly the whole way is mapped
    let known: f64 = l
        .iter()
        .enumerate()
        .filter(|(_, x)| x.1 != 0)
        .map(|(i, x)| l.get(i + 1).map_or(r.distance_m, |n| n.0) - x.0)
        .sum();
    assert!(known / r.distance_m > 0.9, "{:.1} % known", 100.0 * known / r.distance_m);
}
