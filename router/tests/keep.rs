//! The side of keep steps (forks, motorway exits) on real data (`data/oberbayern.snr`; skipped when it is missing):
//! the side the route takes relative to the other branch, not its own bend, so arrow, text, voice and the
//! recommended lanes agree.

use sidenav_router::guide::{Kind, Modifier, Step};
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

/// From Plinganserstraße 134, München (the address point).
fn from_plinganserstrasse(g: &Graph, to: P, street: Option<&str>) -> Route {
    let opts = Options { side: Side::Any, target_street: street.map(String::from), ..Options::default() };
    plan(g, P::new(48.1028040, 11.5404511), to, &opts, Lang::De).unwrap()
}

fn near<'a>(r: &'a Route, lat: f64, lon: f64) -> &'a Step {
    r.steps
        .iter()
        .find(|s| sidenav_router::geo::dist(s.location, P::new(lat, lon)) < 15.0)
        .unwrap_or_else(|| panic!("no step at {lat},{lon}"))
}

/// The recommended lanes' side: Some(true) when they include the rightmost car lane but not the leftmost.
fn lanes_right(s: &Step) -> Option<bool> {
    let cars: Vec<bool> = s.lanes.as_ref()?.iter().filter(|l| l.car).map(|l| l.ok).collect();
    match (*cars.first()?, *cars.last()?) {
        (false, true) => Some(true),
        (true, false) => Some(false),
        _ => None,
    }
}

/// Every keep step says the side of its modifier ("links/rechts halten"), and its lanes lie on that side.
fn keeps_agree(r: &Route) {
    for s in r.steps.iter().filter(|s| s.kind == Kind::Fork || (s.kind == Kind::OffRamp && s.text.contains("halten"))) {
        let right = match s.modifier {
            Some(Modifier::SlightRight) => true,
            Some(Modifier::SlightLeft) => false,
            m => panic!("keep step without a side: {m:?} {}", s.text),
        };
        let word = if right { "rechts halten" } else { "links halten" };
        assert!(s.text.to_lowercase().contains(word) && s.say.contains(word), "{:?}: {} / {}", s.modifier, s.text, s.say);
        if let Some(l) = lanes_right(s) {
            assert_eq!(l, right, "lanes against the side: {}", s.text);
        }
    }
}

#[test]
fn airport_keeps_right_at_dreieck_muenchen_flughafen() {
    let Some(g) = graph() else { return };
    // to the airport (Terminal 2 forecourt); at Dreieck München-Flughafen (exit 6) the ramp leaves the A 92 nearly
    // straight on (the motorway bends left), the two right lanes of four go to it
    let r = from_plinganserstrasse(&g, P::new(48.3538, 11.7861), None);
    let s = near(&r, 48.3471582, 11.7215534);
    assert_eq!((s.kind, s.junction.as_deref()), (Kind::OffRamp, Some("Dreieck München-Flughafen")));
    assert_eq!(s.modifier, Some(Modifier::SlightRight));
    assert!(s.text.starts_with("Am Dreieck München-Flughafen rechts halten"), "{}", s.text);
    assert!(s.say.starts_with("am Dreieck München-Flughafen rechts halten"), "{}", s.say);
    assert_eq!(lanes_right(s), Some(true));
    keeps_agree(&r);
}

#[test]
fn landsberg_keeps_left_at_dreieck_muenchen_sued_west() {
    let Some(g) = graph() else { return };
    // to Landsberg am Lech, Hauptplatz: at Dreieck München-Süd-West the A 96 goes on to the left of the A 99 ramp
    let r = from_plinganserstrasse(&g, P::new(48.049810, 10.877640), Some("Hauptplatz"));
    let s = near(&r, 48.1286219, 11.4084756);
    assert_eq!((s.kind, s.junction.as_deref()), (Kind::Fork, Some("Dreieck München-Süd-West")));
    assert_eq!(s.modifier, Some(Modifier::SlightLeft));
    assert!(s.text.starts_with("Am Dreieck München-Süd-West links halten"), "{}", s.text);
    assert!(s.say.starts_with("am Dreieck München-Süd-West links halten"), "{}", s.say);
    assert_eq!(lanes_right(s), Some(false));
    keeps_agree(&r);
}
