//! Street names along a route (`Route::names`), on real data: `data/oberbayern.snr`; skipped when it is missing.

use sidenav_router::guide::UNNAMED_GAP_M;
use sidenav_router::{plan, Graph, Lang, Options, Route, Side, P};
use std::path::PathBuf;

fn graph() -> Option<Graph> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/oberbayern.snr");
    if !p.exists() {
        eprintln!("skipping: {} not found", p.display());
        return None;
    }
    Some(Graph::open(&p).unwrap())
}

fn check_shape(r: &Route) {
    let n = &r.names;
    assert_eq!(n[0].0, 0.0, "{n:?}");
    assert!(n.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 != w[1].1), "{n:?}");
    assert!(n.last().unwrap().0 < r.distance_m);
    // no short unnamed piece between two named ones
    for (i, x) in n.iter().enumerate().skip(1) {
        if x.1.is_empty() {
            let end = n.get(i + 1).map_or(r.distance_m, |y| y.0);
            assert!(end - x.0 >= UNNAMED_GAP_M - 0.1, "{x:?} in {n:?}");
        }
    }
}

fn names(r: &Route) -> Vec<&str> {
    r.names.iter().map(|x| x.1.as_str()).collect()
}

#[test]
fn marienplatz_to_plinganserstrasse_names_every_street() {
    let Some(g) = graph() else { return };
    let o = Options { side: Side::Right, target_street: Some("Plinganserstraße".into()), ..Options::default() };
    let r = plan(&g, P::new(48.13743, 11.57549), P::new(48.1028040, 11.5404511), &o, Lang::De).unwrap();
    check_shape(&r);
    // the steps only know Rindermarkt and Plinganserstraße; the streets between are name changes
    let n = names(&r);
    let pos = |s: &str| n.iter().position(|&x| x == s).unwrap_or_else(|| panic!("{s} missing in {n:?}"));
    assert!(pos("Rindermarkt") < pos("Oberanger"), "{n:?}");
    assert!(pos("Oberanger") < pos("Lindwurmstraße"), "{n:?}");
    assert!(pos("Lindwurmstraße") < pos("Plinganserstraße"), "{n:?}");
    assert_eq!(*n.last().unwrap(), "Plinganserstraße");
    // a separate list: no step for these
    assert!(r.steps.iter().all(|s| s.road != "Oberanger" && s.road != "Lindwurmstraße"));
}

#[test]
fn a_motorway_without_a_name_shows_its_ref() {
    let Some(g) = graph() else { return };
    let r = plan(&g, P::new(48.049810, 10.877640), P::new(48.092040, 11.507760), &Options::default(), Lang::De).unwrap();
    check_shape(&r);
    let n = names(&r);
    assert!(n.contains(&"→ A 96") && n.contains(&"A 96"), "{n:?}");
    assert_eq!(*n.last().unwrap(), "Staffelseestraße");
}
