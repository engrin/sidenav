//! A destination beyond the end of an edge is never reached by turning round at that end (a U-turn 0 m before the
//! arrival). Real data: `data/oberbayern.snr`; skipped when it is missing.

use sidenav_router::guide::{describe, Kind, Route};
use sidenav_router::route::{route, Path};
use sidenav_router::{Graph, Lang, Options, Side, P};
use std::path::PathBuf;

fn graph() -> Option<Graph> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/oberbayern.snr");
    if !p.exists() {
        eprintln!("skipping: {} not found", p.display());
        return None;
    }
    Some(Graph::open(&p).unwrap())
}

fn run(g: &Graph, from: P, to: P, side: Side, street: &str) -> (Path, Route) {
    let opts = Options { side, target_street: Some(street.into()), ..Options::default() };
    let path = route(g, from, to, &opts).unwrap();
    let r = describe(g, &path, side, Lang::De);
    (path, r)
}

/// No turnaround onto the last edge, and no "Wenden" right at the destination.
fn no_uturn_at_the_end(path: &Path, r: &Route) {
    let d = &path.dedges;
    assert!(d.len() < 2 || d[d.len() - 1] != d[d.len() - 2] ^ 1, "route ends with a U-turn: {:?}", &d[d.len().saturating_sub(3)..]);
    no_uturn_step_at_the_end(r);
}

fn no_uturn_step_at_the_end(r: &Route) {
    let uturn = r.steps.iter().find(|s| s.kind == Kind::Uturn && r.distance_m - s.at_m < 1.0);
    assert!(uturn.is_none(), "U-turn at the destination: {:?}", uturn.map(|s| &s.text));
}

#[test]
fn no_uturn_beyond_the_end_of_a_street() {
    let Some(g) = graph() else { return };
    // Dietzfelbingerplatz, München-Riem (batch pair 75): the point lies beyond the end of the edge. The left side
    // used to be "reached" by turning round at that node; now it is not satisfied, like the right side's route.
    let (from, to) = (P::new(48.09119, 11.63835), P::new(48.0868, 11.63735));
    let (path, r) = run(&g, from, to, Side::Left, "Dietzfelbingerplatz");
    no_uturn_at_the_end(&path, &r);
    assert!(!r.side_satisfied);
    let (path, r) = run(&g, from, to, Side::Right, "Dietzfelbingerplatz");
    no_uturn_at_the_end(&path, &r);
    assert!(r.side_satisfied);
}

#[test]
fn no_side_beyond_a_dead_end() {
    let Some(g) = graph() else { return };
    // Friedrich-Fröbel-Straße (batch pair 124): the point lies beyond the end of a dead end, so it has no side
    let (path, r) = run(&g, P::new(47.87654, 11.88848), P::new(48.05899, 11.68579), Side::Right, "Friedrich-Fröbel-Straße");
    no_uturn_at_the_end(&path, &r);
    assert_eq!(r.arrive_side, None);
    assert!(r.side_satisfied);
}

#[test]
fn no_uturn_just_short_of_the_end() {
    let Some(g) = graph() else { return };
    // Hauptstraße, Garching (batch pair 265): the point projects 5 cm short of the end node of one edge. The left
    // side is now reached on the edge beyond that node, by turning round 100 m further on: not at the destination.
    let (path, r) = run(&g, P::new(48.14327, 11.64726), P::new(48.29134, 11.6829), Side::Left, "Hauptstraße");
    no_uturn_step_at_the_end(&r);
    assert!(!path.end.at_end);
    assert_eq!(r.arrive_side, Some(Side::Left));
}

/// No U-turn step within `m` metres before the arrival.
fn no_uturn_step_within(r: &Route, m: f64) {
    let before: Vec<f64> = r.steps.iter().filter(|s| s.kind == Kind::Uturn).map(|s| r.distance_m - s.at_m).collect();
    assert!(before.iter().all(|&b| b >= m), "U-turn {before:?} m before the destination");
}

#[test]
fn turning_in_at_the_end_still_arrives() {
    let Some(g) = graph() else { return };
    // Dürnstein, Egling (batch pair 67): the point lies beyond the node where Dürnstein leaves the St 2071. Turning
    // in from the St 2071 there reaches the right side; it must not turn round on the St 2071 8 m before instead.
    let (path, r) = run(&g, P::new(48.13446, 11.68849), P::new(47.9724, 11.47666), Side::Right, "Dürnstein");
    no_uturn_at_the_end(&path, &r);
    no_uturn_step_within(&r, 150.0);
    assert!(path.end.at_end);
    assert_eq!(r.arrive_side, Some(Side::Right));
    assert!(r.side_satisfied);
    // Alpenstraße, Freilassing (batch pair 91): turning left into it from Talstraße, no 6 km detour
    let (path, r) = run(&g, P::new(47.7931, 12.89052), P::new(47.84247, 12.96352), Side::Left, "Alpenstraße");
    no_uturn_at_the_end(&path, &r);
    no_uturn_step_within(&r, 150.0);
    assert_eq!(r.arrive_side, Some(Side::Left));
    assert!(r.side_satisfied);
    assert!(r.distance_m < 18_000.0, "{:.0} m", r.distance_m);
}
