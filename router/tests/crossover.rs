//! Turning around through the gap between two carriageways counts as a U-turn. Real data: `data/oberbayern.snr`;
//! skipped when it is missing.

use sidenav_router::format::class;
use sidenav_router::geo::dist;
use sidenav_router::route::{gap_uturns, route, Options, Side};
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

/// The directed edge from node position `a` to node position `b` (found by position, so a rebuilt map still works).
fn dedge(g: &Graph, a: P, b: P) -> u32 {
    (0..g.edge_count() as u32 * 2)
        .find(|&d| dist(g.node(g.d_tail(d)), a) < 1.0 && dist(g.node(g.d_head(d)), b) < 1.0 && g.d_speed_kmh(d) > 0)
        .unwrap_or_else(|| panic!("no edge {a:?} -> {b:?}"))
}

// Frankfurter Ring (primary, dual carriageway) at Freimanner Bahnhofstraße / Joseph-Dollinger-Bogen, München: a
// 13 m link joins the westbound carriageway (node N) and the eastbound one (node S).
const N: P = P { lat: 48.186551, lon: 11.605999 };
const S: P = P { lat: 48.186452, lon: 11.605897 };

#[test]
fn turnaround_through_the_gap_is_found_on_a_path() {
    let Some(g) = graph() else { return };
    let west_in = dedge(&g, P::new(48.186477, 11.606664), N);
    let gap = dedge(&g, N, S);
    let east_out = dedge(&g, S, P::new(48.186355, 11.606628));
    assert_eq!(gap_uturns(&g, &[west_in, gap, east_out]), vec![(0, 2)]);
    // straight across from the side street and left onto the carriageway is no turnaround
    let side_in = dedge(&g, P::new(48.186729, 11.606053), N);
    assert!(gap_uturns(&g, &[side_in, gap, east_out]).is_empty());
}

#[test]
fn no_turnaround_through_the_gap_of_a_main_road() {
    let Some(g) = graph() else { return };
    // westbound on Frankfurter Ring, destination on the right of the eastbound carriageway, just behind: before, the
    // route turned through the 13 m gap ("Wenden"); a U-turn in the middle of a primary road is not allowed
    let opts = Options { side: Side::Right, ..Options::default() };
    let r = route(&g, P::new(48.18652, 11.6063), P::new(48.18630, 11.60626), &opts).unwrap();
    assert!(r.side_satisfied);
    for (i, j) in gap_uturns(&g, &r.dedges) {
        let c = g.info(r.dedges[i] >> 1).class.min(g.info(r.dedges[j] >> 1).class);
        assert!(c > class::PRIMARY, "turnaround on a main road at {:?}", g.node(g.d_head(r.dedges[i])));
    }
    let len: f64 = r.dedges.iter().map(|&d| g.edge_len_m(d >> 1)).sum();
    assert!(len > 300.0, "{len:.0} m: drove straight back");
}

#[test]
fn the_street_opposite_still_crosses_the_gap() {
    let Some(g) = graph() else { return };
    // south on Freimanner Bahnhofstraße, across the westbound carriageway and left onto the eastbound one
    let opts = Options { side: Side::Right, ..Options::default() };
    let r = route(&g, P::new(48.18705, 11.60612), P::new(48.18630, 11.60626), &opts).unwrap();
    let gap = dedge(&g, N, S);
    assert!(r.dedges.contains(&gap), "{:?}", r.dedges);
    assert!(gap_uturns(&g, &r.dedges).is_empty());
}
