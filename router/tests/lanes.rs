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

fn route(g: &Graph, from: (f64, f64), to: (f64, f64), street: &str) -> Route {
    let opts = Options { target_street: Some(street.into()), ..Options::default() };
    plan(g, P::new(from.0, from.1), P::new(to.0, to.1), &opts, Lang::De).unwrap()
}

#[test]
fn look_ahead_picks_the_lanes_for_the_next_turn_too() {
    let Some(g) = graph() else { return };
    // batch pair 289 (to Kaufingerstraße): Sonnenstraße (way 28395840, left|left|through|through|right), left onto
    // Schwanthalerstraße and 87 m on right onto Herzogspitalstraße: the right one of the two left-turn lanes
    let r = route(&g, (48.36923, 11.40164), (48.137, 11.57312), "Kaufingerstraße");
    let s = near(&r, 48.137396, 11.5647292);
    assert_eq!(s.road, "Schwanthalerstraße");
    assert_eq!(strip(s), lanes(&[("left", false), ("left", true), ("through", false), ("through", false), ("right", false)]));
    assert_eq!(s.say_lanes, "die zweite Spur von links benutzen");

    // batch pair 110: Tegernseer Landstraße, B 13 (way 43331016, through|through|slight_right|slight_right), keep
    // right and 90 m on right onto Münchner-Kindl-Weg: the right lane
    let r = route(&g, (48.34202, 11.34496), (48.09516, 11.58563), "Kastenseestraße");
    let s = near(&r, 48.0955698, 11.5876053);
    assert_eq!(strip(s), lanes(&[("through", false), ("through", false), ("slight_right", false), ("slight_right", true)]));
    assert_eq!(s.say_lanes, "die rechte Spur benutzen");

    // batch pair 118: B 11 (way 1009987973, through|through|right), keep right onto the ramp (primary_link) that
    // no way leaves right of: the right arrow is this branch's
    let r = route(&g, (47.89459, 11.37344), (47.68501, 11.55663), "Fuchspfad");
    let s = near(&r, 47.8925891, 11.4444127);
    assert_eq!(strip(s), lanes(&[("through", false), ("through", false), ("right", true)]));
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

#[test]
fn route_follows_the_lane_arrows_through_a_junction_box() {
    let Some(g) = graph() else { return };
    // Oskar-von-Miller-Ring westbound at Gabelsbergerstraße, München: the outer branch (way 878572896,
    // right|right) does not turn left onto the Ring (way 1525507625); the route keeps left onto the inner branch
    // (way 310971850, left|left|left). On the approach (way 4000480, left|left|through|through): the two left lanes.
    let opts = Options { start_heading: Some(267.0), ..Options::default() };
    let r = plan(&g, P::new(48.14563, 11.57575), P::new(48.1442, 11.57425), &opts, Lang::De).unwrap();
    let s = near(&r, 48.1456147, 11.5753508);
    assert_eq!(strip(s), lanes(&[("left", true), ("left", true), ("through", false), ("through", false)]));
    assert_eq!(s.say_lanes, "die zwei linken Spuren benutzen");
}

#[test]
fn keeping_on_the_motorway_where_lanes_branch_off() {
    let Some(g) = graph() else { return };
    // Plinganserstraße 134 → Landsberg am Lech, Hauptplatz: west on the A 96, which keeps its name past the ramps on
    // the right. Driving past a ramp made no step, so the junction with the A 99 had no lane advice.
    let r = route(&g, (48.1028040, 11.5404511), (48.049810, 10.877640), "Hauptplatz");

    // after the Gräfelfing Tunnel (way 290146639, through|through|through;slight_right|slight_right): an exit to a
    // town (München-Freiham-Süd), no step
    assert!(r.steps.iter().all(|s| sidenav_router::geo::dist(s.location, P::new(48.1304668, 11.4211772)) > 200.0));

    // Dreieck München Süd-West (way 95995652, through|through|slight_right|slight_right, ref:lanes
    // A 96|A 96|A 99|A 99): the two right lanes go onto the A 99, the route keeps to the two left ones
    let s = near(&r, 48.1286219, 11.4084756);
    assert_eq!((s.kind, s.road.as_str()), (Kind::Fork, "A 96"));
    assert_eq!(strip(s), lanes(&[("through", true), ("through", true), ("slight_right", false), ("slight_right", false)]));
    assert_eq!(s.say_lanes, "die zwei linken Spuren benutzen");

    // Gilching-West (way 103394452, lanes=3, none|none|slight_right; the A 96 goes on with two lanes, way
    // 289432078, and had three for kilometres before): the right lane of the A 96 becomes the exit lane, so the
    // route keeps to the two left ones
    let s = near(&r, 48.0930304, 11.2870373);
    assert_eq!((s.kind, s.text.as_str()), (Kind::Fork, "Links halten, weiter auf A 96 Richtung Lindau, Memmingen, Wörthsee"));
    assert_eq!(strip(s), lanes(&[("none", true), ("none", true), ("slight_right", false)]));
    assert_eq!(s.say_lanes, "die zwei linken Spuren benutzen");

    // exits to towns and rest areas whose exit lane is added before them stay silent: Germering-Süd (way
    // 327070360, lanes=4, none|none|none|slight_right, three lanes before and after), the rest area Kreuzlinger
    // Forst (way 289441720, the same)
    for (lat, lon) in [(48.11812, 11.390658), (48.110309, 11.348559)] {
        assert!(r.steps.iter().all(|s| sidenav_router::geo::dist(s.location, P::new(lat, lon)) > 200.0));
    }
}

#[test]
fn no_keep_left_where_the_street_goes_on_with_all_its_lanes() {
    let Some(g) = graph() else { return };
    // Plinganserstraße north at the Mittlerer Ring, München: the two lanes (way 25288457, lanes=2, ref B 11) go on
    // as Plinganserstraße (way 25288456, lanes=2, no ref) while the one-lane B 11 (way 25288448, lanes=1) leaves to
    // the right for Brudermühlstraße. Going straight on is no lane choice: no "Links halten" there.
    let fork = P::new(48.109898, 11.539852);
    let plan_to = |to: P| plan(&g, P::new(48.0990, 11.5415), to, &Options::default(), Lang::De).unwrap();
    for (lat, lon) in [(48.1176, 11.5372), (48.1215, 11.5030)] {
        // Am Harras (straight on), Westpark (straight on, then right onto the Ring westbound)
        let r = plan_to(P::new(lat, lon));
        assert!(r.steps.iter().all(|s| sidenav_router::geo::dist(s.location, fork) > 50.0), "keep step to {lat},{lon}");
    }
    // taking the branch still is a step: Sendlinger Tor, along the B 11 onto Brudermühlstraße
    let r = plan_to(P::new(48.1339, 11.5668));
    let s = near(&r, fork.lat, fork.lon);
    assert_eq!((s.kind, s.text.as_str()), (Kind::Fork, "Rechts halten, weiter auf B 11"));
}
