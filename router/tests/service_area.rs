//! Car parks, petrol station forecourts and other roads only for those going there (`EdgeInfo::destination`) are
//! never a way through nor a place to turn around, but a destination inside one is still reached. Real data:
//! `data/oberbayern.snr`; skipped when it is missing.

use sidenav_router::geo::dist;
use sidenav_router::route::{route, Options, Side};
use sidenav_router::{Graph, P};
use std::path::PathBuf;

fn graph() -> Option<Graph> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/oberbayern.snr");
    if !p.exists() {
        eprintln!("skipping: {} not found", p.display());
        return None;
    }
    Some(Graph::open(&p).unwrap())
}

// Frankfurter Ring 241, München: a petrol station on the westbound carriageway (way 293775030, `highway=service`,
// `access=destination`); Ungererstraße 226 lies opposite, on the left of the eastbound carriageway.
const WESTBOUND: P = P { lat: 48.186382, lon: 11.607505 };
const UNGERER_226: P = P { lat: 48.18525, lon: 11.61064 };

#[test]
fn no_turnaround_through_a_petrol_station() {
    let Some(g) = graph() else { return };
    // before, the route turned through the forecourt onto Freimanner Bahnhofstraße and back onto Frankfurter Ring
    let opts = Options { side: Side::Left, target_street: Some("Ungererstraße".into()), ..Options::default() };
    let r = route(&g, WESTBOUND, UNGERER_226, &opts).unwrap();
    assert!(r.side_satisfied);
    let n = r.dedges.len();
    for &d in &r.dedges[1..n - 1] {
        assert!(!g.info(d >> 1).destination, "through a destination-only road at {:?}", g.node(g.d_tail(d)));
    }
}

#[test]
fn a_destination_inside_the_petrol_station_is_reached() {
    let Some(g) = graph() else { return };
    // the forecourt edge nearest to its entrance from Frankfurter Ring
    let entrance = P::new(48.1864663, 11.6067604);
    let e = (0..g.edge_count() as u32)
        .filter(|&e| g.info(e).destination)
        .min_by(|&a, &b| {
            let d = |e: u32| dist(g.node(g.d_tail(e * 2)), entrance).min(dist(g.node(g.d_head(e * 2)), entrance));
            d(a).total_cmp(&d(b))
        })
        .unwrap();
    let (a, b) = (g.node(g.d_tail(e * 2)), g.node(g.d_head(e * 2)));
    assert!(dist(a, entrance).min(dist(b, entrance)) < 1.0, "no forecourt edge at the entrance");
    let inside = P::new((a.lat + b.lat) / 2.0, (a.lon + b.lon) / 2.0);
    let opts = Options { side: Side::Any, ..Options::default() };
    let r = route(&g, P::new(48.186304, 11.608759), inside, &opts).unwrap();
    assert_eq!(r.dedges.last().unwrap() >> 1, e, "ended on {:?}", g.node(g.d_head(*r.dedges.last().unwrap())));
}
