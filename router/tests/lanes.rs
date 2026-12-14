//! Lane advice on real data: `data/oberbayern.snr`; skipped when it is missing. The lanes were checked against the
//! OSM tags (`cargo run --release --example waytags -- ../data/oberbayern-latest.osm.pbf LAT LON`, extract of
//! 2026-12-09).

use sidenav_router::guide::{Kind, Step};
use sidenav_router::{corrections, plan, Graph, Lang, Options, Route, Side, P};
use std::path::PathBuf;

fn graph() -> Option<Graph> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/oberbayern.snr");
    if !p.exists() {
        eprintln!("skipping: {} not found", p.display());
        return None;
    }
    Some(Graph::open(&p).unwrap())
}

/// Landsberg am Lech (Hauptplatz) → Plinganserstraße 134, the reference destination (CLAUDE.md), with local corrections.
fn reference(g: &Graph, side: Side) -> Route {
    let text = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/corrections.toml")).unwrap_or_default();
    let opts = Options {
        side,
        start_side: Side::Right,
        target_street: Some("Plinganserstraße".into()),
        corrections: corrections::parse(&text).unwrap(),
        ..Options::default()
    };
    plan(g, P::new(48.049810, 10.877640), P::new(48.1027669, 11.5401825), &opts, Lang::De).unwrap()
}

fn near<'a>(r: &'a Route, lat: f64, lon: f64) -> &'a Step {
    r.steps
        .iter()
        .find(|s| sidenav_router::geo::dist(s.location, P::new(lat, lon)) < 15.0)
        .unwrap_or_else(|| panic!("no step at {lat},{lon}"))
}

/// (arrows joined with ';', ok) per lane.
fn strip(s: &Step) -> Vec<(String, bool)> {
    s.lanes.as_ref().expect("lanes").iter().map(|l| (l.dirs.join(";"), l.ok)).collect()
}

fn lanes(v: &[(&str, bool)]) -> Vec<(String, bool)> {
    v.iter().map(|&(d, o)| (d.to_string(), o)).collect()
}

#[test]
fn reference_route_lanes() {
    let Some(g) = graph() else { return };
    let r = reference(&g, Side::Left);

    // A 96 towards Munich (way 100871364): turn:lanes=none|none|slight_right|slight_right, destination:lanes
    // "München-Zentrum" on the two left lanes; the route keeps left towards Munich
    let s = near(&r, 48.1231028, 11.4013538);
    assert_eq!(s.kind, Kind::Fork);
    assert_eq!(strip(s), lanes(&[("none", true), ("none", true), ("slight_right", false), ("slight_right", false)]));
    assert_eq!(s.say_lanes, "die zwei linken Spuren benutzen");

    // end of the A 96 (way 178784996, none|none|slight_right|slight_right): the exit to the Mittlerer Ring takes the
    // two right lanes ("München-Sendling" in destination:lanes)
    let s = near(&r, 48.1246264, 11.5124091);
    assert_eq!(s.kind, Kind::OffRamp);
    assert_eq!(strip(s), lanes(&[("none", false), ("none", false), ("slight_right", true), ("slight_right", true)]));
    assert_eq!(s.say_lanes, "die zwei rechten Spuren benutzen");

    // Brudermühlstraße, left onto Plinganserstraße (way 153466916, left|left;through): the design's example
    let s = near(&r, 48.1128609, 11.5396221);
    assert_eq!((s.kind, s.road.as_str()), (Kind::Turn, "Plinganserstraße (B 11)"));
    assert_eq!(strip(s), lanes(&[("left", true), ("left;through", true)]));
    assert_eq!(s.lanes.as_ref().unwrap()[1].use_, Some("left"));
    assert_eq!(s.say_lanes, "beide Spuren");

    // Tölzer Straße, left onto Boschetsrieder Straße (way 1425223841, turn:lanes:backward=none|right): no left arrow,
    // the left lane has none
    let s = near(&r, 48.100439, 11.5382548);
    assert_eq!(strip(s), lanes(&[("none", true), ("right", false)]));
    assert_eq!(s.say_lanes, "die linke Spur benutzen");

    // steps without lane arrows get none
    assert!(r.steps.iter().filter(|s| s.lanes.is_none()).all(|s| s.say_lanes.is_empty()));
}

#[test]
fn json_has_lanes_only_where_mapped() {
    let Some(g) = graph() else { return };
    let r = reference(&g, Side::Right);
    let json = serde_json::to_value(&r).unwrap();
    for s in json["steps"].as_array().unwrap() {
        assert!(s.get("say_lanes").is_some());
        if let Some(l) = s.get("lanes") {
            assert!(l.as_array().unwrap().len() >= 2);
        }
    }
}
