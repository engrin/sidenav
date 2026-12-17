//! Live traffic is matched to motorways and trunk roads only. Needs `data/bremen.snr`; skipped when it is missing.

use sidenav_router::corrections::{resolve, resolve_traffic, Correction, Kind};
use sidenav_router::format::class;
use sidenav_router::geo::bearing;
use sidenav_router::route::snap;
use sidenav_router::Graph;
use std::path::PathBuf;

fn graph() -> Option<Graph> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/bremen.snr");
    if !p.exists() {
        eprintln!("skipping: {} not found", p.display());
        return None;
    }
    Some(Graph::open(&p).unwrap())
}

#[test]
fn traffic_matches_motorway_class_roads_only() {
    let Some(g) = graph() else { return };
    let big = |d: u32| g.info(d >> 1).class <= class::TRUNK;
    // a jam point on every smaller road within 25 m of a motorway or trunk road, heading along that smaller road:
    // the user's own corrections match the smaller road, live traffic only the big one (or nothing)
    let (mut cases, mut beside) = (0, 0);
    for e in 0..g.edge_count() as u32 {
        let i = g.info(e);
        if i.class <= class::TRUNK || i.speed_fwd == 0 {
            continue;
        }
        let pts = g.edge_points(e);
        let k = (pts.len() - 1) / 2;
        let at = pts[k];
        if !snap(&g, at, 25.0).iter().any(|s| g.info(s.edge).class <= class::TRUNK) {
            continue;
        }
        let c = [Correction { kind: Kind::Delay, at: [at.lat, at.lon], heading: Some(bearing(pts[k], pts[k + 1])), seconds: Some(60.0), note: None }];
        cases += 1;
        let own = resolve(&g, &c);
        if own.delay_s.keys().any(|&d| d >> 1 == e) {
            beside += 1;
        }
        let t = resolve_traffic(&g, &c);
        assert!(t.delay_s.keys().all(|&d| big(d)), "edge {e}: {:?}", t.delay_s);
        assert_eq!(t.delay_s.is_empty(), t.unmatched == [0]);
    }
    assert!(beside > 20, "{beside} of {cases} points beside a motorway or trunk road matched the smaller road");
}
